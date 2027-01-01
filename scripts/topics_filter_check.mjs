// C03: DOM/logic tests for the client-side topic filter
// (crates/rainbow-ui/src/js/45-topics.js). Runs the module source against
// a minimal fake DOM and a fake localStorage, so the filter contract is
// checked without a browser: restore, hide/show, chip text, storage
// writes, Show all, Edit focus, corrupt storage, and the pure helpers.
// The real-browser half of this contract lands with C18 (cloud_flow_check).
//
// Usage: node scripts/topics_filter_check.mjs
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const SRC = readFileSync(
  new URL("../crates/rainbow-ui/src/js/45-topics.js", import.meta.url),
  "utf8",
);

// The filter is a privacy feature: it must never touch the network, a
// cookie, or any other transport. Banned shapes, not behaviour guesses.
for (const banned of [
  "fetch(",
  "XMLHttpRequest",
  "sendBeacon",
  "document.cookie",
  "WebSocket",
  "EventSource",
  "import(",
]) {
  assert.ok(!SRC.includes(banned), `module must not contain ${banned}`);
}

// ---- minimal fake DOM (supports exactly the selectors the module uses) ----

function makeEl(tag) {
  return {
    tagName: tag.toUpperCase(),
    attrs: {},
    children: [],
    className: "",
    checked: false,
    disabled: false,
    hidden: false,
    value: "",
    textContent: "",
    focused: false,
    listeners: {},
    setAttribute(k, v) {
      this.attrs[k] = String(v);
    },
    getAttribute(k) {
      return k in this.attrs ? this.attrs[k] : null;
    },
    addEventListener(t, fn) {
      (this.listeners[t] = this.listeners[t] || []).push(fn);
    },
    fire(t) {
      for (const fn of this.listeners[t] || []) fn({ target: this });
    },
    focus() {
      this.focused = true;
    },
    querySelectorAll(sel) {
      return queryAll(this, sel);
    },
  };
}

function matches(el, sel) {
  if (sel === 'input[type="checkbox"]') {
    return el.tagName === "INPUT" && el.attrs.type === "checkbox";
  }
  if (sel === "main .card[data-topic]") {
    return (
      el.tagName === "ARTICLE" &&
      el.className.split(/\s+/).includes("card") &&
      "data-topic" in el.attrs
    );
  }
  throw new Error(`fake DOM does not support selector: ${sel}`);
}

function queryAll(root, sel) {
  const out = [];
  (function walk(el) {
    for (const c of el.children) {
      if (matches(c, sel)) out.push(c);
      walk(c);
    }
  })(root);
  return out;
}

function makeStorage(initial) {
  const m = new Map(Object.entries(initial || {}));
  return {
    getItem: (k) => (m.has(k) ? m.get(k) : null),
    setItem: (k, v) => m.set(k, String(v)),
    removeItem: (k) => m.delete(k),
    dump: () => Object.fromEntries(m),
  };
}

// Build a /topics-like page: picker with one checkbox per topic, cards
// carrying data-topic, and the pre-rendered chip.
function buildPage({ topics, cards, stored }) {
  const byId = {};
  const main = makeEl("main");
  const picker = makeEl("fieldset");
  picker.attrs.id = "topic-picker";
  byId["topic-picker"] = picker;
  const boxes = topics.map((t) => {
    const b = makeEl("input");
    b.attrs.type = "checkbox";
    b.value = t;
    picker.children.push(b);
    return b;
  });
  const cardEls = cards.map((topic) => {
    const c = makeEl("article");
    c.className = "card";
    c.attrs["data-topic"] = topic;
    main.children.push(c);
    return c;
  });
  const label = makeEl("span");
  label.attrs.id = "topic-chip-label";
  label.textContent = "Showing all stories";
  const edit = makeEl("button");
  edit.attrs.id = "topic-edit";
  edit.disabled = true;
  const showAll = makeEl("button");
  showAll.attrs.id = "topic-show-all";
  showAll.disabled = true;
  byId["topic-chip-label"] = label;
  byId["topic-edit"] = edit;
  byId["topic-show-all"] = showAll;
  const document = {
    getElementById: (id) => byId[id] || null,
    querySelectorAll: (sel) => queryAll(main, sel),
  };
  return {
    document,
    storage: makeStorage(stored),
    boxes,
    cardEls,
    label,
    edit,
    showAll,
  };
}

const PURE_EXPORTS =
  "\n;return { rbTopicParse, rbTopicSave, rbTopicVisible, rbTopicChipText };";

function load(page) {
  // The module runs its top-level wiring exactly like the browser bundle;
  // `document` and `localStorage` are the injected fakes.
  const factory = new Function("document", "localStorage", SRC + PURE_EXPORTS);
  const api = factory(page.document, page.storage);
  return { ...page, ...api };
}

const TOPICS = ["astronomy", "science", "world"];
const CARDS = ["science", "world", "astronomy", "science"];

// 1. Fresh visit, nothing stored: every story stays visible.
{
  const p = load(buildPage({ topics: TOPICS, cards: CARDS }));
  assert.deepEqual(p.boxes.map((b) => b.checked), [false, false, false]);
  assert.deepEqual(p.cardEls.map((c) => c.hidden), CARDS.map(() => false));
  assert.equal(p.label.textContent, "Showing all stories");
  assert.equal(p.edit.disabled, true);
  assert.equal(p.showAll.disabled, true);
  assert.deepEqual(p.storage.dump(), {});
}

// 2. Stored selection: restore checks, hides the rest, updates the chip.
{
  const p = load(
    buildPage({ topics: TOPICS, cards: CARDS, stored: { "rainbow-topics": '["science"]' } }),
  );
  assert.deepEqual(p.boxes.map((b) => b.checked), [false, true, false]);
  assert.deepEqual(p.cardEls.map((c) => c.hidden), [false, true, true, false]);
  assert.equal(p.label.textContent, "Showing: science");
  assert.equal(p.edit.disabled, false);
  assert.equal(p.showAll.disabled, false);
}

// 3. Toggling a box stores the selection and re-renders immediately.
{
  const p = load(
    buildPage({ topics: TOPICS, cards: CARDS, stored: { "rainbow-topics": '["science"]' } }),
  );
  p.boxes[2].checked = true; // world
  p.boxes[2].fire("change");
  assert.equal(p.storage.getItem("rainbow-topics"), '["science","world"]');
  assert.equal(p.label.textContent, "Showing: science, world");
  assert.deepEqual(p.cardEls.map((c) => c.hidden), [false, false, true, false]);
}

// 4. Unchecking the last topic shows everything again and clears storage.
{
  const p = load(buildPage({ topics: TOPICS, cards: CARDS }));
  p.boxes[1].checked = true;
  p.boxes[1].fire("change");
  p.boxes[1].checked = false;
  p.boxes[1].fire("change");
  assert.equal(p.storage.getItem("rainbow-topics"), null);
  assert.deepEqual(p.cardEls.map((c) => c.hidden), CARDS.map(() => false));
  assert.equal(p.label.textContent, "Showing all stories");
  assert.equal(p.edit.disabled, true);
}

// 5. "Show all" clears boxes, storage, chip and card visibility at once.
{
  const p = load(
    buildPage({ topics: TOPICS, cards: CARDS, stored: { "rainbow-topics": '["world","astronomy"]' } }),
  );
  assert.equal(p.label.textContent, "Showing: astronomy, world");
  p.showAll.fire("click");
  assert.deepEqual(p.boxes.map((b) => b.checked), [false, false, false]);
  assert.equal(p.storage.getItem("rainbow-topics"), null);
  assert.deepEqual(p.cardEls.map((c) => c.hidden), CARDS.map(() => false));
  assert.equal(p.label.textContent, "Showing all stories");
}

// 6. "Edit" focuses the first checkbox (keyboard path back to the picker).
{
  const p = load(buildPage({ topics: TOPICS, cards: CARDS }));
  p.edit.fire("click");
  assert.equal(p.boxes[0].focused, true);
}

// 7. Corrupt or foreign storage is treated as "no selection", never fatal.
{
  for (const raw of ["not json", '{"a":1}', '"science"', '[1,2,null,""]']) {
    const p = load(
      buildPage({ topics: TOPICS, cards: CARDS, stored: { "rainbow-topics": raw } }),
    );
    assert.deepEqual(p.cardEls.map((c) => c.hidden), CARDS.map(() => false), `raw ${raw}`);
    assert.equal(p.label.textContent, "Showing all stories", `raw ${raw}`);
  }
}

// 8. A stored topic with no picker row (no stories left) is dropped from
//    storage so storage matches what the picker can show.
{
  const p = load(
    buildPage({ topics: TOPICS, cards: CARDS, stored: { "rainbow-topics": '["ghost"]' } }),
  );
  assert.equal(p.storage.getItem("rainbow-topics"), null);
  assert.deepEqual(p.cardEls.map((c) => c.hidden), CARDS.map(() => false));
}

// 9. The pure helpers, straight up.
{
  const p = load(buildPage({ topics: TOPICS, cards: CARDS }));
  assert.equal(p.rbTopicVisible("x", []), true, "empty selection shows all");
  assert.equal(p.rbTopicVisible("x", null), true, "no selection shows all");
  assert.equal(p.rbTopicVisible("x", ["x"]), true);
  assert.equal(p.rbTopicVisible("x", ["y"]), false);
  assert.equal(p.rbTopicChipText([]), "Showing all stories");
  assert.equal(p.rbTopicChipText(["a", "b"]), "Showing: a, b");
  assert.deepEqual(p.rbTopicParse('["a","a","b"]'), ["a", "b"], "dedupe");
  assert.deepEqual(p.rbTopicParse(null), []);
  assert.deepEqual(p.rbTopicParse("broken"), []);
  assert.deepEqual(p.rbTopicParse('{"a":1}'), [], "non-array");
  assert.deepEqual(p.rbTopicParse('[1,"ok",null,""]'), ["ok"], "strings only");
  p.rbTopicSave(["a"]);
  assert.equal(p.storage.getItem("rainbow-topics"), '["a"]');
  p.rbTopicSave([]);
  assert.equal(p.storage.getItem("rainbow-topics"), null, "empty clears");
}

console.log("topics_filter_check: all C03 filter assertions passed");