"use strict";
const tokenEl = document.getElementById("token");
const listEl = document.getElementById("tasks");
const statusEl = document.getElementById("status");

async function api(method, path, body) {
  const res = await fetch(path, {
    method,
    headers: { "x-api-token": tokenEl.value, "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || ("HTTP " + res.status));
  return data;
}

async function refresh() {
  statusEl.textContent = "";
  try {
    const data = await api("GET", "/api/tasks?limit=100&offset=0");
    listEl.replaceChildren();
    for (const task of data.tasks) {
      const li = document.createElement("li");
      if (task.done) li.className = "done";
      const label = document.createElement("span");
      label.textContent = task.title; // textContent: never inject title as HTML
      const toggle = document.createElement("button");
      toggle.textContent = task.done ? "Reopen" : "Done";
      toggle.onclick = async () => { await api("PATCH", "/api/tasks/" + task.id, { done: !task.done }); refresh(); };
      const del = document.createElement("button");
      del.textContent = "Delete";
      del.onclick = async () => { await api("DELETE", "/api/tasks/" + task.id); refresh(); };
      li.append(label, toggle, del);
      listEl.append(li);
    }
  } catch (e) {
    statusEl.textContent = e.message;
  }
}

document.getElementById("add").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const titleEl = document.getElementById("title");
  try {
    await api("POST", "/api/tasks", { title: titleEl.value });
    titleEl.value = "";
    refresh();
  } catch (e) {
    statusEl.textContent = e.message;
  }
});
tokenEl.addEventListener("change", refresh);
refresh();
