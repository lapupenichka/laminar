import { defaultKeymap } from "@codemirror/commands";
import { json as jsonLanguage } from "@codemirror/lang-json";
import { HighlightStyle, codeFolding, foldGutter, foldKeymap, syntaxHighlighting } from "@codemirror/language";
import { highlightSelectionMatches, openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { useEffect, useRef } from "react";
import { type Key, type T, useT } from "../i18n";
import { hasMod, keyOf } from "../lib/platform";

const highlight = HighlightStyle.define([
  { tag: tags.propertyName, color: "var(--code-key)" },
  { tag: tags.string, color: "var(--code-string)" },
  { tag: tags.number, color: "var(--code-number)" },
  { tag: tags.bool, color: "var(--code-bool)" },
  { tag: tags.null, color: "var(--code-null)", fontStyle: "italic" },
  { tag: [tags.brace, tags.squareBracket, tags.separator, tags.punctuation], color: "var(--code-punct)" },
]);

const base: Extension = [
  lineNumbers(),
  highlightActiveLineGutter(),
  highlightSpecialChars(),
  drawSelection(),
  codeFolding(),
  foldGutter({
    markerDOM: (open) => {
      const el = document.createElement("span");
      el.textContent = open ? "▾" : "▸";
      return el;
    },
  }),
  EditorState.readOnly.of(true),
  EditorState.tabSize.of(2),
  search({ top: true }),
  highlightSelectionMatches(),
  syntaxHighlighting(highlight),
  keymap.of([...searchKeymap, ...foldKeymap, ...defaultKeymap]),
  EditorView.theme({
    "&": { height: "100%" },
    ".cm-content": { padding: "8px 0" },
    ".cm-line": { padding: "0 12px 0 6px" },
  }),
];

const PHRASES: Record<string, Key> = {
  Find: "code.find",
  next: "code.next",
  previous: "code.previous",
  all: "code.all",
  "match case": "code.matchCase",
  regexp: "code.regexp",
  "by word": "code.byWord",
  close: "common.dismiss",
  "Go to line": "code.goToLine",
  go: "code.go",
};

function phrases(t: T): Extension {
  return EditorState.phrases.of(Object.fromEntries(Object.entries(PHRASES).map(([theirs, key]) => [theirs, t(key)])));
}

const wrapping = new Compartment();
const wrapped = (on: boolean) => (on ? EditorView.lineWrapping : []);

export function CodeView({ value, json, wrap }: { value: string; json: boolean; wrap: boolean }) {
  const t = useT();
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);

  useEffect(() => {
    const v = new EditorView({ parent: host.current! });
    view.current = v;
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !hasMod(e) || e.shiftKey || e.altKey || keyOf(e) !== "f") return;
      e.preventDefault();
      openSearchPanel(v);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      v.destroy();
    };
  }, []);

  useEffect(() => {
    const extensions = [base, phrases(t), json ? jsonLanguage() : [], wrapping.of(wrapped(wrap))];
    view.current!.setState(EditorState.create({ doc: value, extensions }));
  }, [value, json, t]);

  useEffect(() => {
    view.current!.dispatch({ effects: wrapping.reconfigure(wrapped(wrap)) });
  }, [wrap]);

  return <div ref={host} className="min-h-0 flex-1 overflow-hidden" />;
}
