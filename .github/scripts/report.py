"""Open a GitHub issue (which emails the owner) about a sync or build run that failed, or that
settled conflicts by itself. It keeps a short summary and the debugging lines, so whoever
fixes it later (a person or an AI) does not depend on the run's logs, which GitHub deletes.
  report.py            needs GH_TOKEN, GITHUB_REPOSITORY, GITHUB_RUN_ID (--dry-run: print only)"""
import json
import os
import re
import subprocess
import sys
import time

repo, run_id = os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_RUN_ID"]
owner = repo.split("/")[0]
dry = "--dry-run" in sys.argv


def gh(*args, data=None):
    return subprocess.run(["gh", "api", *args], input=data, capture_output=True, encoding="utf-8", errors="replace", check=True).stdout


def job_log(job_id):
    """The log has colour codes, which newer gh refuses to print without the flag."""
    path = f"repos/{repo}/actions/jobs/{job_id}/logs"
    try:
        return gh(path, "--allow-escape-sequences")
    except subprocess.CalledProcessError as e:
        if "unknown flag" not in e.stderr:
            raise
        return gh(path)


def clean(log):
    out = []
    for line in log.splitlines():
        if "\x1b[36;1m" in line:  # the step's own script, echoed
            continue
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        out.append(re.sub(r"^\ufeff?\d{4}-\d\d-\d\dT[\d:.]+Z ?", "", line))
    return out


ERROR = re.compile(r"^(error(\[\w+\])?:|CONFLICT|##\[error\]|##\[warning\]Tu giai|warning: unused|fatal:| ! \[rejected\]|test .* FAILED|thread .* panicked|\S+: (giu phan NaviMusic|gan lai|khong gan lai))")


def errors(lines):
    """Error lines with what the compiler says right under them."""
    out, keep = [], 0
    for line in lines:
        if ERROR.match(line):
            keep = 6 if line.startswith(("error", "thread")) else 1
        if keep and line.strip():
            out.append(line[:200])
            keep -= 1
        else:
            keep = 0
    return out


def block(title, lines, limit):
    text = "\n".join(lines)[-limit:].replace("```", "'''")
    return f"\n### {title}\n```\n{text}\n```\n" if text else ""


jobs = json.loads(gh(f"repos/{repo}/actions/runs/{run_id}/jobs?per_page=50"))["jobs"]
failed, notes, debug, hunks, tail, tag = [], [], [], [], [], ""
for job in jobs:
    if job["status"] != "completed" or job["conclusion"] == "skipped":
        continue
    lines = []
    for attempt in range(8):  # a job's log can take a while to be there after it ends
        try:
            lines = clean(job_log(job['id']))
            break
        except subprocess.CalledProcessError as e:
            print(f"log {job['name']}, lan {attempt + 1}: {e.stderr.strip()[:200]}", file=sys.stderr)
            time.sleep(15)
    for line in lines:
        m = re.match(r"(?:Ban moi: |SYNC-TAG )(v\S+)", line)
        if m:
            tag = m.group(1)
    inside = False
    for line in lines:
        if line in ("=== XUNG DOT", "=== HET XUNG DOT"):
            inside = line == "=== XUNG DOT"
        elif inside:
            hunks.append(line)
    debug += errors(lines)
    if job["conclusion"] == "failure":
        steps = ", ".join(s["name"] for s in job.get("steps", []) if s["conclusion"] == "failure")
        failed.append(f"{job['name']}: {steps or 'job khong chay duoc'}")
        tail += [f"--- {job['name']}"] + [l[:200] for l in lines if l.strip()][-60:]
        try:  # why a job never started (billing, limits) is only here
            notes += [a["message"][:300] for a in json.loads(gh(f"repos/{repo}/check-runs/{job['id']}/annotations")) if a["annotation_level"] == "failure"]
        except subprocess.CalledProcessError:
            pass

what = os.environ.get("GITHUB_WORKFLOW", "workflow")
if failed:
    title = f"LỖI: {what} {tag}".strip()
    summary = "Bước lỗi: " + "; ".join(failed) + ". Chưa phát hành được bản mới từ lần chạy này."
elif os.environ.get("TEST_REPORT") == "true":
    title = "Thử báo lỗi (có thể đóng)"
    summary = "Issue thử để kiểm tra mail từ GitHub, không có lỗi."
else:
    title = f"Tool tự sửa: {tag}"
    summary = "Tool đã tự sửa (gắn lại thay đổi NaviMusic lên code ytm-rs, giữ phần NaviMusic, hoặc cargo fix); build và test đạt, đã đẩy code. Nên xem lại có mất thay đổi nào của ytm-rs không."
short = list(dict.fromkeys(l for l in debug if l.startswith(("error", "CONFLICT (content)", "##[error]", "test "))))[:6] or notes[:3]

body = f"@{owner}\n\n**{summary}**\n\nLần chạy: https://github.com/{repo}/actions/runs/{run_id} (commit {os.environ.get('GITHUB_SHA', '')[:7]})\n"
body += block("Tóm tắt lỗi", short, 1500)
body += block("Chỗ xung đột (HEAD = NaviMusic, dưới ===== = ytm-rs)", hunks, 15000)
body += block("Debug", notes + debug, 15000)
body += block("Cuối log", tail, 20000)
if tag:
    body += (
        "\n### Tái hiện để sửa\n```\ngit remote add ytmrs https://github.com/grapedjuice/ytm-rs.git\n"
        f"git fetch ytmrs refs/tags/{tag}:refs/tags/{tag} --no-tags\ngit config merge.conflictstyle diff3\n"
        f"git merge --no-ff --no-commit '{tag}^{{commit}}'\ncargo clippy --locked --all-targets -- -D warnings && cargo test --locked\n```\n"
        "Quy tắc tự giải: `.github/scripts/resolve_merge.py`; luồng: `.github/workflows/sync-ytm-rs.yml`.\n"
    )

if dry:
    print(title, body, sep="\n")
    sys.exit()
# One open issue per problem: the sync runs every 3 hours and would repeat it.
for issue in json.loads(gh(f"repos/{repo}/issues?state=open&per_page=100")):
    if issue["title"] == title:
        print(f"Da co issue #{issue['number']}")
        sys.exit()
print(json.loads(gh(f"repos/{repo}/issues", "--input", "-", data=json.dumps({"title": title, "body": body})))["html_url"])
