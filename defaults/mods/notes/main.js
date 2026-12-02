// A note on a tab or a pane, opened as a window from the right-click menu
// with props { kind: "tab" | "pane", id }. Markdown or plain text, up to
// 100,000 characters. Herdr keeps a note with its tab (tab.note, pane.note),
// so it survives a restart and goes when its tab or pane closes. The window
// closes on Esc, a click outside it, or a switch to another tab; Cmd+E
// switches between View and Edit.

import { View, div } from "gpui-kit";
import { v_flex, h_flex, EditorState, Editor, TextView } from "gpui-base";
import { props, closeOverlay, theme, settings, spaces, panes, notes, run, focused } from "herdr";

const LIMIT = 100_000;
const count = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

// Whether the tab or pane is still open.
function open(kind, id) {
  return kind === "tab" ? spaces().some((s) => (s.tabs ?? []).some((t) => t.id === id)) : panes().some((p) => p.pane === id);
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
    const saved = notes()[`${p.kind}:${p.id}`];
    this.note = { text: saved?.text ?? "", format: saved?.format ?? "markdown" };
    this.editing = this.note.text === "";
    this.clipped = false;
    // Edits are saved a moment after typing stops, and at once on a switch or close.
    this.dirty = false;
    cx.timer.every(500, () => this.save());
    // The tab shown when it opened: showing another closes it.
    this.tab = focused()?.tab ?? null;
    this.closed = false;
    this.handle = cx.focus_handle();
    this.makeEditor();
    if (this.editing) this.editor.focus();
    else {
      this.viewer = this.state(true);
      this.handle.focus();
    }
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    this.save();
    closeOverlay(props()?.overlay);
  }

  save() {
    if (!this.dirty || !open(this.kind, this.id)) return;
    this.dirty = false;
    const { text, format } = this.note;
    if (this.kind === "tab") run("tab.note", { id: this.id, text, format });
    else run("pane.note", { pane: this.id, text, format });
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
      this.dirty = true;
      cx.notify();
    });
  }

  setFormat(format, cx) {
    if (this.note.format === format) return;
    this.note.format = format;
    this.dirty = true;
    this.save();
    this.makeEditor();
    if (this.editing) this.editor.focus();
    else this.viewer = this.state(true);
    cx.notify();
  }

  setEditing(editing, cx) {
    this.editing = editing;
    this.save();
    if (editing) this.editor.focus();
    else {
      this.viewer = this.state(true);
      this.handle.focus();
    }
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
    // Presses go on to the window's text selection (Herdr doesn't drag a
    // window from selectable text), so stopping them here would stop selecting.
    if (this.note.format === "markdown")
      return div()
        .id("note-view")
        .flex_1()
        .min_h(0)
        .px(14)
        .py(10)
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
    const shown = focused()?.tab ?? null;
    if (this.tab && shown && shown !== this.tab) this.close();
    return v_flex()
      .id("notes")
      .track_focus(this.handle)
      .on_key_down((e, cx) => {
        if (e.key === "escape") { cx.stop_propagation(); this.close(); }
        else if (e.keystroke === "cmd-e") { cx.stop_propagation(); this.setEditing(!this.editing, cx); }
      })
      .on_mouse_down_out(() => this.close())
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
          .child(this.button("close", "✕", false, () => this.close())),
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
          .child(this.clipped ? "Cut at the 100,000-character limit" : `Kept with the ${this.kind}: gone when it closes`)
          .child(h_flex().gap(12).child(div().text_color(t.dim).child("⌘E view/edit · Esc close")).child(`${count(n)} / ${count(LIMIT)}`)),
      );
  }
}
