const byId = (id) => document.getElementById(id);
const states = {
  backlog: ["Backlog", "◌"], todo: ["Todo", "○"], in_progress: ["In progress", "◐"],
  done: ["Done", "●"], canceled: ["Canceled", "×"],
};
const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
let issues = [], cursor = null, project = null, selected = null, listRun = 0, detailRun = 0, commentOffset = 0;
let detailOpener;
const projectButtons = [byId("all")];
const node = (tag, className, text) => {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
};
const icon = (status) => {
  const el = node("span", "state-icon", states[status]?.[1] ?? "○");
  el.dataset.state = status;
  el.setAttribute("aria-hidden", "true");
  return el;
};
async function request(path) {
  const response = await fetch(path, { headers: { Accept: "application/json" } });
  if (!response.ok) throw new Error("HTTP " + response.status);
  return { data: await response.json(), next: response.headers.get("x-next-cursor") };
}
function renderIssues() {
  const q = byId("search").value.trim().toLowerCase();
  const shown = issues.filter((i) => (i.title + " " + (i.key ?? "")).toLowerCase().includes(q));
  const groups = byId("groups");
  groups.replaceChildren();
  byId("notice").textContent = shown.length ? "" : q ? "No matches in the loaded issues." : "No issues here yet. Run make seed for sample data.";
  for (const [status, [label]] of Object.entries(states)) {
    const matches = shown.filter((i) => i.status === status);
    if (!matches.length) continue;
    const section = node("section", "group");
    const heading = node("h2");
    heading.append(icon(status), document.createTextNode(label), node("span", "count", matches.length));
    section.append(heading);
    for (const issue of matches) {
      const button = node("button", "issue");
      button.dataset.issueId = issue.id;
      const active = selected === issue.id;
      button.classList.toggle("selected", active);
      button.setAttribute("aria-pressed", active ? "true" : "false");
      button.append(icon(status), node("span", "issue-key", issue.key ?? "—"), node("span", "issue-title", issue.title));
      button.addEventListener("click", () => openIssue(issue, button));
      section.append(button);
    }
    groups.append(section);
  }
}
async function loadIssues(append = false) {
  const run = ++listRun;
  const more = byId("more");
  more.disabled = true;
  if (!append) {
    issues = [];
    cursor = null;
    byId("groups").replaceChildren();
    byId("notice").textContent = "Loading issues…";
    more.hidden = true;
  }
  const params = new URLSearchParams({ limit: "50" });
  if (project) params.set("project_id", project);
  if (byId("status").value) params.set("status", byId("status").value);
  if (append && cursor) params.set("cursor", cursor);
  try {
    const { data, next } = await request("/issues?" + params);
    if (run !== listRun) return;
    issues = append ? [...issues, ...data] : data;
    cursor = next;
    renderIssues();
    more.hidden = !cursor;
  } catch {
    if (run === listRun) byId("notice").textContent = "Could not load issues. Refresh to try again.";
  } finally {
    if (run === listRun) more.disabled = false;
  }
}
function setProject(id, title, button) {
  project = id;
  byId("heading").textContent = title;
  byId("crumb").textContent = title;
  for (const item of projectButtons) {
    item.classList.toggle("active", item === button);
    item.setAttribute("aria-pressed", item === button ? "true" : "false");
  }
  closeIssue();
  loadIssues();
}
async function loadProjects() {
  try {
    for (let offset = 0;; offset += 100) {
      const { data } = await request("/projects?limit=100&offset=" + offset);
      for (const item of data) {
        const button = node("button", "nav");
        button.setAttribute("aria-pressed", "false");
        button.append(node("span", "", item.key), document.createTextNode(item.name));
        projectButtons.push(button);
        button.addEventListener("click", () => setProject(item.id, item.name, button));
        byId("projects").append(button);
      }
      if (data.length < 100) break;
    }
  } catch {
    byId("projects").append(node("p", "message", "Projects unavailable."));
  }
}
function markSelected() {
  document.querySelectorAll(".issue").forEach((button) => {
    const active = button.dataset.issueId === selected;
    button.classList.toggle("selected", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  });
}
function closeIssue(restoreFocus = false) {
  detailRun++;
  selected = null;
  byId("detail").hidden = true;
  markSelected();
  if (restoreFocus) (detailOpener?.isConnected ? detailOpener : byId("search")).focus();
}
function openIssue(issue, button) {
  selected = issue.id;
  detailOpener = button;
  markSelected();
  commentOffset = 0;
  const run = ++detailRun;
  byId("issue-key").textContent = issue.key ?? "Unassigned issue";
  byId("issue-title").textContent = issue.title;
  byId("issue-state").replaceChildren(icon(issue.status), document.createTextNode(states[issue.status]?.[0] ?? issue.status));
  byId("description").textContent = issue.description || "No description.";
  byId("comments").textContent = "Loading comments…";
  byId("more-comments").hidden = true;
  byId("detail").hidden = false;
  byId("close").focus();
  loadComments(issue.id, run);
}
async function loadComments(id, run) {
  const more = byId("more-comments");
  more.disabled = true;
  try {
    const { data } = await request("/issues/" + encodeURIComponent(id) + "/comments?limit=50&offset=" + commentOffset);
    if (run !== detailRun) return;
    const list = byId("comments");
    if (!commentOffset) list.textContent = data.length ? "" : "No comments yet.";
    for (const comment of data) {
      const card = node("article", "comment");
      const date = new Date(comment.created_at);
      const time = node("time", "", dateFormat.format(date));
      time.dateTime = date.toISOString();
      card.append(time, node("p", "", comment.body));
      list.append(card);
    }
    commentOffset += data.length;
    more.hidden = data.length < 50;
  } catch {
    if (run === detailRun) byId("comments").append(node("p", "message", "Could not load comments."));
  } finally {
    if (run === detailRun) more.disabled = false;
  }
}
byId("all").addEventListener("click", () => setProject(null, "All issues", byId("all")));
byId("search").addEventListener("input", renderIssues);
byId("status").addEventListener("change", () => { closeIssue(); loadIssues(); });
byId("more").addEventListener("click", () => loadIssues(true));
byId("more-comments").addEventListener("click", () => { if (selected) loadComments(selected, detailRun); });
byId("close").addEventListener("click", () => closeIssue(true));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && selected && event.target.closest("#detail")) closeIssue(true);
});
loadProjects();
loadIssues();
