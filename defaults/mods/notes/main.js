// A note on a tab or a pane, opened as a window from the right-click menu
// with props { kind: "tab" | "pane", id }. Markdown or plain text, up to
// 100,000 characters. Notes live in memory only: quitting Herdr drops them.

import { View, div } from "gpui-kit";
import { v_flex, h_flex, EditorState, Editor, TextView } from "gpui-base";
import { props, closeOverlay, theme, settings, spaces, panes } from "herdr";

const LIMIT = 100_000;
const count = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

// Module scope runs once and is shared by every copy, so a note outlives its
// window. Never written to disk. Key: "tab:<id>" or "pane:<id>".
const notes = new Map();

function noteFor(key) {
  if (!notes.has(key)) notes.set(key, { text: "", format: "markdown" });
  return notes.get(key);
}

// Notes whose tab or pane has gone are dropped.
function prune() {
  const tabs = new Set(spaces().flatMap((s) => (s.tabs ?? []).map((t) => t.id)));
  const live = new Set(panes().map((p) => p.pane));
  for (const key of notes.keys()) {
    const [kind, id] = key.split(/:(.*)/);
    if (!(kind === "tab" ? tabs : live).has(id)) notes.delete(key);
  }
}

// What the note is on, for the title bar.
function subject(kind, id) {
  if (kind === "tab") {
    const tab = spaces().flatMap((s) => s.tabs ?? []).find((t) => t.id === id);
    return tab ? `Tab · ${tab.name}` : "Tab (closed)";
  }
  const pane = panes().find((p) => p.pane === id);
  return pane ? `Pane · ${pane.name || pane.title}` : "Pane (closed)";
}

export default class Notes extends View {
  init(_props, cx) {
    const p = props() ?? {};
    this.kind = p.kind;
    this.id = p.id;
    this.key = `${p.kind}:${p.id}`;
    prune();
    this.note = noteFor(this.key);
    this.editing = this.note.text === "";
    this.clipped = false;
    this.makeEditor();
    if (this.editing) this.editor.focus();
    else this.viewer = this.state(true);
  }

  options(readonly) {
    const t = theme();
    return {
      value: this.note.text,
      readonly,
      font_family: settings().font_family,
      line_numbers: false,
      folding: false,
      soft_wrap: true,
      syntax: { keyword: t.ansi5, string: t.ansi2, comment: t.dim, function: t.ansi4, type: t.ansi3, number: t.ansi3, constant: t.ansi6, punctuation: t.muted },
    };
  }

  // An editor state for the note: markdown highlighting if the language is known.
  state(readonly) {
    const opts = this.options(readonly);
    try {
      return EditorState.new({ ...opts, language: this.note.format === "markdown" ? "markdown" : "text" });
    } catch {
      return EditorState.new(opts);
    }
  }

  makeEditor() {
    this.editor = this.state(false);
    this.editor.on("change", (_e, cx) => {
      let text = this.editor.value();
      this.clipped = text.length > LIMIT;
      if (this.clipped) {
        text = text.slice(0, LIMIT);
        this.editor.set_value(text);
      }
      this.note.text = text;
      cx.notify();
    });
  }

  setFormat(format, cx) {
    if (this.note.format === format) return;
    this.note.format = format;
    this.makeEditor();
    if (this.editing) this.editor.focus();
    else this.viewer = this.state(true);
    cx.notify();
  }

  setEditing(editing, cx) {
    this.editing = editing;
    if (editing) this.editor.focus();
    else this.viewer = this.state(true);
    cx.notify();
  }

  // A small toggle button; presses on it don't drag the window.
  button(id, label, on, act) {
    const t = theme();
    return div()
      .id(id)
      .px(8)
      .h(22)
      .flex()
      .items_center()
      .rounded(5)
      .text_size(11.5)
      .cursor_pointer()
      .text_color(on ? t.accent_foreground : t.muted)
      .when(on, (el) => el.bg(t.accent))
      .when(!on, (el) => el.hover((s) => s.bg(t.hover)))
      .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
      .on_click((_e, cx) => { cx.stop_propagation(); act(cx); })
      .child(label);
  }

  body() {
    const t = theme();
    if (this.editing)
      return div()
        .id("note-edit")
        .flex_1()
        .min_h(0)
        .p(8)
        .cursor_text()
        .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
        .child(Editor.new(this.editor).size_full());
    if (!this.note.text)
      return div().flex_1().flex().items_center().justify_center().text_color(t.dim).text_size(12).child("Empty note: Edit to write one");
    if (this.note.format === "markdown")
      return div()
        .id("note-view")
        .flex_1()
        .min_h(0)
        .px(14)
        .py(10)
        .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
        .child(TextView.markdown("note-md", this.note.text).selectable(true).scrollable(true).size_full());
    // Plain text: a read-only copy, selectable and copyable.
    return div()
      .id("note-plain")
      .flex_1()
      .min_h(0)
      .p(8)
      .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
      .child(Editor.new(this.viewer).size_full());
  }

  render(cx) {
    const t = theme();
    const n = this.note.text.length;
    return v_flex()
      .id("notes")
      .size_full()
      .bg(t.popover)
      .text_color(t.foreground)
      .child(
        h_flex()
          .h(34)
          .px(10)
          .gap(6)
          .items_center()
          .flex_none()
          .border_b_1()
          .border_color(t.border)
          .child(div().flex_1().min_w(0).truncate().text_size(12.5).child(subject(this.kind, this.id)))
          .child(this.button("fmt-md", "Markdown", this.note.format === "markdown", (cx) => this.setFormat("markdown", cx)))
          .child(this.button("fmt-txt", "Plain", this.note.format === "plain", (cx) => this.setFormat("plain", cx)))
          .child(div().w(1).h(16).mx(2).bg(t.border))
          .child(this.button("mode-view", "View", !this.editing, (cx) => this.setEditing(false, cx)))
          .child(this.button("mode-edit", "Edit", this.editing, (cx) => this.setEditing(true, cx)))
          .child(this.button("close", "✕", false, () => closeOverlay(props()?.overlay))),
      )
      .child(this.body())
      .child(
        h_flex()
          .h(22)
          .px(10)
          .flex_none()
          .items_center()
          .justify_between()
          .border_t_1()
          .border_color(t.border)
          .text_size(10.5)
          .text_color(this.clipped || n >= LIMIT ? t.blocked : t.dim)
          .child(this.clipped ? "Cut at the 100,000-character limit" : "In memory only: gone when Herdr quits")
          .child(`${count(n)} / ${count(LIMIT)}`),
      );
  }
}
