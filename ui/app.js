"use strict";

const $ = id => document.getElementById(id);
const { invoke } = window.__TAURI__.core;
const reportError = error => receive({ type: "error", message: String(error) });
// Keep draft writes in input order, even if the WebView dispatches calls concurrently.
let pendingEdit = Promise.resolve();
const fields = [...document.querySelectorAll("[data-field]")];
const tabs = [...document.querySelectorAll("[data-tab]")];
const jumps = [...document.querySelectorAll("[data-to]")];
const panels = jumps.map(button => $(button.dataset.to));
const shortcuts = {o:"openCard", s:"saveCard", e:"exportCard"};
const zoomModes = ["fit", "fill", "detail"];
let data, catalog, example, blank, art, macOS, baseWidth;
let revision = 0, isExample = false, canExport = false, busy = false, timer;

function element(kind, className, text) {
  const node = document.createElement(kind);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

function input(placeholder, limit, label, value = "") {
  const field = element("input");
  field.maxLength = limit;
  field.placeholder = placeholder;
  field.value = value;
  field.setAttribute("aria-label", label);
  return field;
}

function notify(text, path) {
  clearTimeout(timer);
  $("notice").textContent = text;
  if (path) $("notice").append(element("span", "", path));
  $("notice").hidden = false;
  timer = setTimeout(() => $("notice").hidden = true, path ? 5200 : 3500);
}

function buttons() {
  $("exportCard").disabled = busy || !canExport;
  $("saveCard").disabled = busy || isExample || !$("error").hidden;
  $("openCard").disabled = busy;
}

function empty(d) {
  return !fields.some(field => d[field.dataset.field].trim()) &&
    !Object.values(d.total_overrides).some(s => s.trim()) &&
    !Object.keys(catalog).some(group => d[group].length);
}

function refresh(persist = true) {
  isExample = empty(data);
  $("caption").textContent = isExample ? "Example preview" : "Live preview";
  $("caption").parentNode.classList.toggle("sample",isExample);
  $("notice").hidden = true;
  $("error").hidden = true;
  canExport = false;
  buttons();
  const payload = { id: ++revision, data: structuredClone(data), persist, sample: isExample };
  pendingEdit = pendingEdit.then(() => invoke("edit", payload)).then(receive).catch(reportError);
}

// Section positions come from Rust's actual layout, in the same units as the card.
let sectionOffsets = [], section = -1;
function follow(index) {
  section = index;
  const paper = $("paper");
  const scale = $("preview").clientWidth / baseWidth;
  const column = index === 2 ? 1 : index >= 3 ? 2 : 0;
  const overview = {metabits: 510, knowledge: 1000, event_badges: 1460};
  const left = index < 0 ? (overview[document.activeElement?.dataset.field] || 0) : column * baseWidth / 3;
  paper.scrollLeft = paper.classList.contains("detail") ? left * scale : 0;
  paper.scrollTop = Math.max(0, (sectionOffsets[index] || 0) * scale - 6);
}

function tab(name) {
  for (const item of tabs) {
    const selected = item.dataset.tab === name;
    item.setAttribute("aria-pressed", selected);
    $(item.dataset.tab).hidden = !selected;
  }
  $("editor").scrollTop = 0;
  follow(panels.indexOf($(name).querySelector("section")));
}

function image(key) {
  if (key === "idea_tap" || key === "entropy_tap") {
    const tap = element("span","tap");
    tap.append(image("hand"),image(key.split("_")[0]));
    return tap;
  }
  const img = element("img");
  img.alt = "";
  img.draggable = false;
  img.src = "data:image/png;base64," + art.images[key];
  return img;
}

function upgrades() {
  const rows = $("upgrades");
  const values = new Map(data.upgrades.map(item => [item.name, item.multiplier]));
  const inputs = new Map();
  rows.replaceChildren();
  function update() {
    data.upgrades = [...inputs].map(([name,field]) => ({ name, multiplier:field.value.trim() }))
      .filter(item => item.multiplier);
    refresh();
  }
  for (const {name, sprite} of catalog.upgrades) {
    const label = element("label", "upgrade");
    const title = element("span", "", name);
    title.prepend(image(sprite));
    label.append(title);
    const field = input("×1.00", 18, name + " multiplier", values.get(name));
    field.inputMode = "decimal";
    inputs.set(name,field);
    field.oninput = update;
    label.append(field);
    rows.append(label);
  }
}

function augmentTotals(container, group) {
  const metrics = group === "darwinium" ?
    [["entropy", "Entropy"], ["idea", "Idea"]] : [["simulation_speed", "Simulation Speed"]];
  const row = element("div", "totalFields");
  for (const [key,title] of metrics) {
    const label = element("label");
    const caption = element("span", "", title);
    caption.prepend(image(key));
    const field = input("×1.0", 18, title + " augment total", data.total_overrides[key]);
    field.inputMode = "decimal";
    field.dataset.total = key;
    field.oninput = () => {
      data.total_overrides[key] = field.value;
      refresh();
    };
    label.append(caption,field);
    row.append(label);
  }
  container.append(row, element("p", "totalNote", "Green totals update automatically. Type a value from your shop to override a total. Clear it to resume automatic updates."));
}

function itemButton(item, isModule) {
  const button = element("button");
  button.innerHTML = '<svg aria-hidden="true"><use href="#check"/></svg>';
  if (isModule) {
    for (const [key, color] of Object.entries(item.colors)) {
      button.style.setProperty("--module-" + key, color);
    }
    button.append(element("span", "letter", item.letter));
    if (item.name === "Alpha") button.title = "Primordial Life · Entropy Tap";
  } else {
    button.append(image(item.sprite));
    const stat = item.stat === "SimulationSpeed" ? "Simulation Speed" : item.stat;
    button.title = stat + " ×" + ((100 + item.bonus) / 100).toFixed(2);
  }
  button.append(element("span", "itemName", item.name));
  return button;
}

function picks(id, group) {
  const container = $(id);
  const isModule = group === "modules";
  const choices = element("div", isModule ? "picks modules" : "picks augments");
  const selected = new Set(data[group]);
  const search = input(isModule ? "Find module…" : "Find augment…", 48, "Search " + group);
  search.type = "search";
  const count = element("span", "count");
  const all = element("button");
  all.title = "Applies to matching items";
  const toolbar = element("div", "pickerBar");
  toolbar.append(search, count, all);
  container.replaceChildren();
  if (!isModule) augmentTotals(container, group);
  container.append(toolbar, choices);

  const items = catalog[group].map(item => {
    const button = itemButton(item, isModule);
    button.onclick = () => {
      toggle(item.name, !selected.has(item.name));
      update();
    };
    choices.append(button);
    return { name: item.name, button };
  });

  function toggle(name, on) {
    if (on) selected.add(name);
    else selected.delete(name);
  }

  function display() {
    count.textContent = selected.size + " owned";
    const query = search.value.trim().toLowerCase();
    const visible = [];
    for (const {name, button} of items) {
      button.setAttribute("aria-pressed", selected.has(name));
      button.hidden = !name.toLowerCase().includes(query);
      if (!button.hidden) visible.push(name);
    }
    const select = visible.some(name => !selected.has(name));
    all.disabled = !visible.length;
    all.textContent = select || !visible.length ? "Select all" : "Deselect all";
    all.onclick = () => {
      for (const name of visible) toggle(name, select);
      update();
    };
  }

  function update() {
    data[group] = items.filter(item => selected.has(item.name)).map(item => item.name);
    display();
    refresh();
  }

  search.oninput = display;
  display();
}

function loadCard(card, persist = true) {
  data = structuredClone(card);
  for (const field of fields) field.value = data[field.dataset.field];
  upgrades();
  picks("modules", "modules");
  picks("dAugments", "darwinium");
  picks("lAugments", "logits");
  tab("overview");
  $("paper").scrollTop = 0;
  refresh(persist);
}

function replaceCard(title, action, callback) {
  if (isExample) return callback();
  $("question").textContent = title;
  $("proceed").textContent = action;
  $("confirm").returnValue = "";
  $("confirm").onclose = () => { if ($("confirm").returnValue === "ok") callback(); };
  $("confirm").showModal();
}

function zoom(mode) {
  $("paper").classList.toggle("wide", mode === "fill");
  $("paper").classList.toggle("detail", mode === "detail");
  for (const name of zoomModes) $(name+"Card").setAttribute("aria-pressed", name === mode);
  follow(section);
}

function request(action) {
  busy = true;
  buttons();
  invoke("file", { action, data }).then(receive).catch(reportError);
}

function receive(event) {
  if (event.id !== undefined && event.id !== revision) return;
  switch (event.type) {
    case "initial":
      ({catalog, example, blank, art, macOS, baseWidth} = event);
      for (const [key, id] of Object.entries(shortcuts)) {
        const button = $(id);
        button.title += " (" + (macOS ? "⌘" : "Ctrl+") + key.toUpperCase() + ")";
        button.setAttribute("aria-keyshortcuts", (macOS ? "Meta+" : "Control+") + key.toUpperCase());
      }
      $("artStatus").textContent = art.custom
        ? art.custom + " of " + Object.keys(art.images).length + " loaded" : "Built-in symbols";
      $("artFolder").textContent = art.folder || "Could not locate the artwork folder.";
      $("finderHint").hidden = !macOS || !art.folder;
      if (art.skipped.length) {
        $("artStatus").textContent += " · " + art.skipped.length + " skipped";
        $("artSkipped").hidden = false;
        $("artSkipped").textContent = "Could not load " + art.skipped.join(", ") +
          ". Check that each PNG is readable, at most 8 MiB and no larger than 2048 × 2048.";
      }
      for (const img of document.querySelectorAll("[data-icon]")) {
        img.src = "data:image/png;base64," + art.images[img.dataset.icon];
      }
      loadCard(event.current,false);
      if (event.warning) notify(event.warning);
      break;
    case "status":
      for (const field of document.querySelectorAll("[data-total]")) {
        const auto = event.totals[field.dataset.total];
        field.placeholder = auto;
        field.title = "Calculated from augments " + auto;
      }
      $("draftStatus").textContent = isExample ? "Your data stays on this device" :
        event.error ? "Draft not saved" : "Draft saved on this device";
      if (event.error) notify(event.error);
      break;
    case "preview":
      sectionOffsets = event.sections;
      $("preview").src = "data:image/png;base64," + event.src;
      $("preview").hidden = false;
      $("size").textContent = event.width + " × " + event.height;
      canExport = !isExample;
      break;
    case "invalid":
      $("error").textContent = event.message;
      $("error").hidden = false;
      $("draftStatus").textContent = "Check your entries";
      canExport = false;
      break;
    case "open":
      busy = false;
      loadCard(event.data);
      break;
    case "error":
    case "success":
      busy = false;
      notify(event.message,event.path);
      break;
    case "cancel":
      busy = false;
      break;
  }
  buttons();
}

jumps.forEach((button,index) => {
  button.onclick = () => {
    panels[index].scrollIntoView({block:"start"});
    follow(index);
  };
});
$("editor").addEventListener("focusin", event => {
  const parent = event.target.closest("section");
  if (parent) follow(panels.indexOf(parent));
});
for (const field of fields) {
  field.oninput = () => {
    data[field.dataset.field] = field.value;
    refresh();
  };
}
tabs.forEach(item => item.onclick = () => tab(item.dataset.tab));
$("today").onclick = () => {
  const now = new Date();
  const date = new Date(now.getTime()-now.getTimezoneOffset()*60000);
  const field = document.querySelector("[data-field=date]");
  field.value = date.toISOString().slice(0, 10);
  field.oninput();
};
for (const mode of zoomModes) $(mode+"Card").onclick = () => zoom(mode);
$("preview").onload = () => follow(section);
$("preview").onclick = event => {
  if ($("paper").classList.contains("detail")) return zoom("fit");
  const x = event.offsetX / $("preview").clientWidth;
  const y = event.offsetY * baseWidth / $("preview").clientWidth;
  section = y < sectionOffsets[0] ? -1 : x < 1/3 ? (y >= sectionOffsets[1] ? 1 : 0) : x < 2/3 ? 2 : (y >= sectionOffsets[4] ? 4 : 3);
  zoom("detail");
  if (section < 0) $("paper").scrollLeft = Math.floor(x * 3) * $("preview").clientWidth / 3;
};
$("newCard").onclick = () => replaceCard("Start a new card?", "Start new", () => loadCard(blank));
$("example").onclick = () => replaceCard("Load the example?", "Use example", () => loadCard(example));
$("saveCard").onclick = () => request("save");
$("exportCard").onclick = () => request("export");
$("openCard").onclick = () => replaceCard("Open another card?", "Choose file", () => request("open"));
function shortcut(e) {
  const primary = macOS ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  if (!primary || e.altKey || e.shiftKey || e.isComposing || $("confirm").open) return;
  return shortcuts[e.key.toLowerCase()];
}
document.addEventListener("keydown", e => {
  const action = shortcut(e);
  if (action) {e.preventDefault(); $(action).click();}
});
window.__TAURI__.event.listen("preview", event => receive(event.payload))
  .then(() => invoke("initialize"))
  .then(receive)
  .catch(reportError);
