const byId = (id) => document.getElementById(id);
const states = {
  backlog: ["Backlog", "◌"], todo: ["Todo", "○"], in_progress: ["In progress", "◐"],
  done: ["Done", "●"], canceled: ["Canceled", "×"],
};
const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
let issues = [], cursor = null, project = null, selected = null, listRun = 0, detailRun = 0, commentOffset = 0;
let detailOpener;
let currentUser = null;
const projects = new Map();
const roles = {
  admin: ["Admin", "You can edit issues, post comments and manage members."],
  member: ["Member", "You can edit issues and post comments."],
  viewer: ["Viewer", "You can read issues and comments only."],
};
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
async function request(path, options = {}) {
  const response = await fetch(path, { ...options, headers: { Accept: "application/json", ...options.headers } });
  if (response.status === 401 && path !== "/session") location.reload();
  if (!response.ok) {
    const error = new Error("HTTP " + response.status);
    error.status = response.status;
    throw error;
  }
  return { data: response.status === 204 ? null : await response.json(), next: response.headers.get("x-next-cursor") };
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
  const role = projects.get(id)?.my_role;
  byId("access").hidden = !role;
  if (role) {
    byId("my-role").textContent = "Your role · " + roles[role][0];
    byId("permissions").textContent = roles[role][1];
  }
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
        projects.set(item.id, item);
        if (item.my_role) {
          const label = roles[item.my_role][0];
          button.append(node("small", "role-tag", label));
          button.title = "Your role · " + label;
        }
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
  const role = projects.get(issue.project_id)?.my_role;
  const readonly = Boolean(currentUser && (!role || role === "viewer"));
  byId("issue-role").hidden = !role;
  if (role) byId("issue-role").textContent = "Your role · " + roles[role][0];
  byId("subtask-form").hidden = readonly;
  byId("assignee-save").hidden = readonly;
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
  byId("parent-issue").hidden = !issue.parent_id;
  byId("parent-issue").onclick = issue.parent_id ? async () => {
    try {
      const { data } = await request("/issues/" + encodeURIComponent(issue.parent_id));
      if (run === detailRun) openIssue(data, null);
    } catch {
      if (run === detailRun) byId("parent-issue").textContent = "Could not open parent. Retry";
    }
  } : null;
  byId("parent-issue").textContent = "Open parent issue";
  byId("subtask-area").hidden = Boolean(issue.parent_id);
  byId("subtask-form").reset();
  byId("subtask-submit").disabled = false;
  byId("subtask-notice").textContent = "";
  byId("subtasks").textContent = "Loading subtasks…";
  byId("more-subtasks").hidden = true;
  subtaskCursor = null;
  if (!issue.parent_id) loadSubtasks(issue.id, run);
  const users = availableUsers();
  loadComments(issue.id, run, users);
  loadAssignee(issue.id, run, "", users);
}
async function loadComments(id, run, users = availableUsers()) {
  const more = byId("more-comments");
  more.disabled = true;
  try {
    const [{ data }, directory] = await Promise.all([
      request("/issues/" + encodeURIComponent(id) + "/comments?limit=50&offset=" + commentOffset),
      users.catch(() => []),
    ]);
    const names = new Map(directory.map((user) => [user.id, user.display_name]));
    if (run !== detailRun) return;
    const list = byId("comments");
    if (!commentOffset) list.textContent = data.length ? "" : "No comments yet.";
    for (const comment of data) {
      const card = node("article", "comment");
      const date = new Date(comment.created_at);
      const time = node("time", "", dateFormat.format(date));
      time.dateTime = date.toISOString();
      if (comment.author_id) {
        const author = node("strong", "", names.get(comment.author_id) ?? comment.author_id);
        author.title = comment.author_id;
        card.append(author, " · ");
      }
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
function subtaskPath(id) {
  return "/issues/" + encodeURIComponent(id) + "/subtasks";
}
let subtaskCursor = null;

async function loadSubtasks(id, run, append = false) {
  const more = byId("more-subtasks");
  more.disabled = true;
  const params = new URLSearchParams({ limit: "25" });
  if (append && subtaskCursor) params.set("cursor", subtaskCursor);
  try {
    const { data, next } = await request(subtaskPath(id) + "?" + params);
    if (run !== detailRun) return;
    const list = byId("subtasks");
    if (!append) list.replaceChildren();
    if (!append && !data.length) list.append(node("p", "message", "No subtasks yet."));
    for (const item of data) {
      const button = node("button", "subtask");
      button.append(icon(item.status), node("span", "issue-key", item.key ?? "—"), node("span", "", item.title));
      button.addEventListener("click", () => openIssue(item, button));
      list.append(button);
    }
    subtaskCursor = next;
    more.hidden = !next;
  } catch {
    if (run === detailRun) byId("subtasks").textContent = "Could not load subtasks.";
  } finally {
    if (run === detailRun) more.disabled = false;
  }
}

async function postSubtask(event) {
  event.preventDefault();
  if (!selected || byId("subtask-area").hidden) return;
  const parent = selected, run = detailRun;
  const title = byId("subtask-title").value.trim();
  if (!title) return;
  const button = byId("subtask-submit"), notice = byId("subtask-notice");
  button.disabled = true;
  notice.textContent = "Adding subtask…";
  let committed = false;
  try {
    const { data } = await request(subtaskPath(parent), {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title }),
    });
    committed = true;
    if (run === detailRun) byId("subtask-form").reset();
    let visible = false;
    for (let attempt = 0; attempt < 20 && run === detailRun; attempt++) {
      try {
        await request("/issues/" + encodeURIComponent(data.id));
        visible = true;
        break;
      } catch (error) {
        if (error.status !== 404) throw error;
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
    }
    if (run === detailRun) {
      notice.textContent = visible ? "Subtask added." : "Subtask saved. Refresh to see it in the list.";
      await loadSubtasks(parent, run);
      loadIssues();
    }
  } catch {
    if (run === detailRun) notice.textContent = committed
      ? "Subtask saved. Refresh to see it in the list."
      : "Could not confirm the subtask was added. Refresh before retrying.";
  } finally {
    if (run === detailRun) button.disabled = false;
  }
}

let assigneeIssue = null;
async function availableUsers() {
  const users = [];
  for (let offset = 0;; offset += 100) {
    const { data } = await request("/users?limit=100&offset=" + offset);
    users.push(...data);
    if (data.length < 100) return users;
  }
}

async function loadAssignee(id, run, message = "", directory = availableUsers()) {
  const select = byId("assignee");
  const notice = byId("assignee-notice");
  assigneeIssue = null;
  select.disabled = true;
  byId("assignee-save").disabled = true;
  select.replaceChildren(node("option", "", "Loading…"));
  notice.textContent = "";
  try {
    const [{ data: issue }, users] = await Promise.all([
      request("/issues/" + encodeURIComponent(id)), directory,
    ]);
    if (run !== detailRun) return;
    const unassigned = node("option", "", "Unassigned");
    unassigned.value = "";
    select.replaceChildren(unassigned);
    const counts = new Map();
    for (const user of users) counts.set(user.display_name, (counts.get(user.display_name) ?? 0) + 1);
    for (const user of users) {
      const suffix = counts.get(user.display_name) > 1 ? " (" + user.id.slice(-8) + ")" : "";
      const option = node("option", "", user.display_name + suffix);
      option.value = user.id;
      select.append(option);
    }
    select.value = issue.assignee_id ?? "";
    assigneeIssue = issue;
    select.disabled = byId("assignee-save").hidden || users.length === 0;
    notice.textContent = message || (users.length ? "" : "No local users. Run make seed for demo users.");
  } catch {
    if (run === detailRun) notice.textContent = "Could not load assignees.";
  }
}

async function saveAssignee(event) {
  event.preventDefault();
  if (!assigneeIssue || assigneeIssue.id !== selected) return;
  const id = selected, version = assigneeIssue.version, run = detailRun;
  const select = byId("assignee"), save = byId("assignee-save"), notice = byId("assignee-notice");
  const userId = select.value || null;
  save.disabled = true;
  select.disabled = true;
  notice.textContent = "Saving…";
  try {
    const { data } = await request("/issues/" + encodeURIComponent(id) + "/assignee", {
      method: "PUT", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ version, user_id: userId }),
    });
    if (run !== detailRun) return;
    assigneeIssue = { ...assigneeIssue, assignee_id: userId, version: data.version };
    notice.textContent = userId ? "Assignee saved." : "Assignee cleared.";
    select.disabled = false;
  } catch (error) {
    if (run !== detailRun) return;
    if (error.status === 409) {
      await loadAssignee(id, run, "The issue changed elsewhere. Review the current assignee and try again.");
    } else {
      notice.textContent = "Could not confirm the change. Reopen the issue to refresh.";
    }
  }
}

byId("all").addEventListener("click", () => setProject(null, "All issues", byId("all")));
byId("search").addEventListener("input", renderIssues);
byId("status").addEventListener("change", () => { closeIssue(); loadIssues(); });
byId("more").addEventListener("click", () => loadIssues(true));
byId("more-comments").addEventListener("click", () => { if (selected) loadComments(selected, detailRun); });
byId("subtask-form").addEventListener("submit", postSubtask);
byId("more-subtasks").addEventListener("click", () => { if (selected && subtaskCursor) loadSubtasks(selected, detailRun, true); });
byId("assignee-form").addEventListener("submit", saveAssignee);
byId("assignee").addEventListener("change", () => {
  if (!assigneeIssue || assigneeIssue.id !== selected) return;
  const value = byId("assignee").value || null;
  byId("assignee-save").disabled = value === (assigneeIssue.assignee_id ?? null);
});
byId("close").addEventListener("click", () => closeIssue(true));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && selected && event.target.closest("#detail")) closeIssue(true);
});

byId("login").addEventListener("cancel", (event) => event.preventDefault());
byId("credentials").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  const button = form.querySelector("button");
  button.disabled = true;
  try {
    const response = await fetch("/session", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(Object.fromEntries(new FormData(form))),
    });
    if (response.ok) return location.reload();
    byId("login-error").textContent = response.status === 401
      ? "Incorrect username or password." : "Could not sign in. Please try again.";
  } catch {
    byId("login-error").textContent = "Could not reach Kanri.";
  } finally {
    button.disabled = false;
  }
});
byId("logout").addEventListener("click", async () => {
  try {
    const response = await fetch("/session", { method: "DELETE" });
    if (response.ok) return location.reload();
  } catch {
    // Keep the workspace open until the server confirms logout.
  }
  byId("notice").textContent = "Could not sign out. Please try again.";
});
async function start() {
  try {
    const { data: user } = await request("/session");
    currentUser = user;
    if (user) {
      byId("identity").textContent = user.display_name;
      byId("logout").hidden = false;
      byId("logout").title = "Signed in as " + user.display_name;
    }
    await loadProjects();
    loadIssues();
  } catch (error) {
    if (error.status === 401) byId("login").showModal();
    else byId("notice").textContent = "Could not load the session. Reload to retry.";
  }
}
start();

const panel = byId("member-panel");
const memberPath = () => "/projects/" + encodeURIComponent(project) + "/members";
byId("members-close").onclick = () => panel.close();
byId("members").onclick = () => {
  byId("member-project").textContent = projects.get(project).name;
  panel.showModal();
  showMembers();
};
async function showMembers(message = "") {
  const path = memberPath();
  const list = byId("member-list"), form = byId("add-member");
  const notice = byId("member-notice");
  list.replaceChildren();
  form.hidden = true;
  byId("member-summary").textContent = "";
  notice.textContent = "Loading members…";
  try {
    const { data } = await request(path);
    if (path !== memberPath() || !panel.open) return;
    const me = data.find((member) => member.user_id === currentUser.id);
    if (me?.role !== projects.get(project).my_role) return location.reload();
    const admin = me.role === "admin";
    byId("member-summary").textContent = "Your role · " + roles[me.role][0] + ". " + roles[me.role][1];
    for (const member of data) {
      const mine = member.user_id === currentUser.id;
      const row = node("div", "member-row");
      const name = node("strong", "", member.display_name + (mine ? " (you)" : ""));
      name.append(node("small", "", member.user_id));
      row.append(name);
      if (admin && !mine) {
        const select = node("select");
        select.setAttribute("aria-label", "Role for " + member.display_name);
        for (const [role, [label]] of Object.entries(roles)) select.add(new Option(label, role));
        select.value = member.role;
        select.onchange = () => {
          const next = select.value;
          select.value = member.role;
          if (confirm("Change " + member.display_name + " to " + roles[next][0] + "?")) {
            updateMember(member.user_id, next);
          }
        };
        const remove = node("button", "more", "Remove");
        remove.onclick = () => {
          if (confirm("Remove " + member.display_name + " from this project?")) updateMember(member.user_id, null);
        };
        row.append(select, remove);
      } else {
        row.append(node("span", "role-tag", roles[member.role][0]));
      }
      list.append(row);
    }
    notice.textContent = message;
    if (!admin) return;
    const existing = new Set(data.map((m) => m.user_id));
    const users = await availableUsers();
    if (path !== memberPath() || !panel.open) return;
    const candidate = byId("candidate");
    candidate.replaceChildren(new Option("Select a user", ""));
    for (const user of users) {
      if (!existing.has(user.id)) candidate.add(new Option(user.display_name + " · " + user.id.slice(-8), user.id));
    }
    byId("new-role").value = "member";
    form.hidden = candidate.options.length === 1;
  } catch (error) {
    if (error.status === 404) return location.reload();
    notice.textContent = "Could not load members. Reopen to retry.";
  }
}
async function updateMember(id, role) {
  const path = memberPath();
  const notice = byId("member-notice");
  notice.textContent = "Saving…";
  panel.querySelectorAll("form, #member-list").forEach((el) => { el.inert = true; });
  try {
    await request(path + "/" + encodeURIComponent(id), role ? {
      method: "PUT", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ role }),
    } : { method: "DELETE" });
    if (path === memberPath()) await showMembers("Membership updated.");
  } catch (error) {
    if (error.status === 403 || error.status === 404) return location.reload();
    notice.textContent = "Could not update membership. Try again.";
  } finally {
    panel.querySelectorAll("form, #member-list").forEach((el) => { el.inert = false; });
  }
}
byId("add-member").onsubmit = (event) => {
  event.preventDefault();
  updateMember(byId("candidate").value, byId("new-role").value);
};
