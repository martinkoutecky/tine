import { msg, render, t } from "../i18n";
import { DialogActions } from "../components/DialogActions";
import { For, Show, createContext, createEffect, createMemo, createSignal, onCleanup, onMount, untrack, useContext, type JSX } from "solid-js";
import { closeFormulaEditor, formulaEditor, type FormulaEditorHome, type FormulaEditorTarget } from "../ui";
import { propertyHomeEditable, setBlockProperty, setPageProperty, node as docNode } from "../document";
import { astToExpr, encodeFormulaExpr, parseFormula, type Ast, type BinaryOp } from ".";
import { newFormulaNameValid } from "./formula";
import { FloatingBox } from "../actions/FloatingBox";
import { refuseStaleWrite } from "../binding";
import { keptBoxAt } from "../keptPlace";

// Deferred catalog messages; property getters resolve in the consuming computation.
const UI_MESSAGES = {
  "formula-and": msg("formula-and"),
  "formula-or": msg("formula-or"),
  "formula-mod": msg("formula-mod"),
  "formula-contains-text": msg("formula-contains-text"),
  "formula-needle": msg("formula-needle"),
  "formula-lowercase": msg("formula-lowercase"),
  "formula-trim-spaces": msg("formula-trim-spaces"),
  "formula-replace-text": msg("formula-replace-text"),
  "formula-search": msg("formula-search"),
  "formula-replacement": msg("formula-replacement"),
  "formula-join-list": msg("formula-join-list"),
  "formula-separator": msg("formula-separator"),
  "formula-round": msg("formula-round"),
  "formula-floor": msg("formula-floor"),
  "formula-ceil": msg("formula-ceil"),
  "formula-absolute": msg("formula-absolute"),
  "formula-fixed-decimals": msg("formula-fixed-decimals"),
  "formula-places": msg("formula-places"),
  "formula-year": msg("formula-year"),
  "formula-month": msg("formula-month"),
  "formula-day": msg("formula-day"),
  "formula-relative-date": msg("formula-relative-date"),
  "formula-format-date": msg("formula-format-date"),
  "formula-format": msg("formula-format"),
  "formula-length": msg("formula-length"),
};

const STDLIB_CHIPS = [
  "if()",
  "isEmpty()",
  "now()",
  "today()",
  ".contains()",
  ".lower()",
  ".trim()",
  ".replace()",
  ".length",
  ".round()",
  ".floor()",
  ".ceil()",
  ".abs()",
  ".toFixed()",
  ".format()",
  ".year",
  ".month",
  ".day",
  ".relative()",
  ".join()",
];

type EditorParseResult = { ok: true; ast: Ast | null } | { ok: false; error: { offset: number; message: string } };

const COMPARISON_OPS: BinaryOp[] = ["==", "!=", "<", "<=", ">", ">="];
const BOOLEAN_OPS: BinaryOp[] = ["&&", "||"];
const ARITHMETIC_OPS: BinaryOp[] = ["+", "-", "*", "/", "%"];
const CONDITION_OPS = new Set<BinaryOp>([...COMPARISON_OPS, ...BOOLEAN_OPS]);
const VALUE_OPS = new Set<BinaryOp>(ARITHMETIC_OPS);
const OPERATOR_OPTIONS: { op: BinaryOp; label: string }[] = [
  { op: "==", label: "=" },
  { op: "!=", label: "≠" },
  { op: "<", label: "<" },
  { op: "<=", label: "≤" },
  { op: ">", label: ">" },
  { op: ">=", label: "≥" },
  { op: "&&", get label() { return render(UI_MESSAGES["formula-and"]); } },
  { op: "||", get label() { return render(UI_MESSAGES["formula-or"]); } },
  { op: "+", label: "+" },
  { op: "-", label: "−" },
  { op: "*", label: "×" },
  { op: "/", label: "÷" },
  { op: "%", get label() { return render(UI_MESSAGES["formula-mod"]); } },
];

type TransformArg = { kind: "text" | "number"; placeholder: string; value: string };
type TransformSpec = {
  name: string;
  label: string;
  group: "text" | "number" | "date" | "any";
  property?: boolean;
  args: TransformArg[];
};

const TRANSFORMS: TransformSpec[] = [
  { name: "contains", get label() { return render(UI_MESSAGES["formula-contains-text"]); }, group: "text", args: [{ kind: "text", get placeholder() { return render(UI_MESSAGES["formula-needle"]); }, value: "" }] },
  { name: "lower", get label() { return render(UI_MESSAGES["formula-lowercase"]); }, group: "text", args: [] },
  { name: "trim", get label() { return render(UI_MESSAGES["formula-trim-spaces"]); }, group: "text", args: [] },
  {
    name: "replace",
    get label() { return render(UI_MESSAGES["formula-replace-text"]); },
    group: "text",
    args: [
      { kind: "text", get placeholder() { return render(UI_MESSAGES["formula-search"]); }, value: "" },
      { kind: "text", get placeholder() { return render(UI_MESSAGES["formula-replacement"]); }, value: "" },
    ],
  },
  { name: "join", get label() { return render(UI_MESSAGES["formula-join-list"]); }, group: "text", args: [{ kind: "text", get placeholder() { return render(UI_MESSAGES["formula-separator"]); }, value: "," }] },
  { name: "round", get label() { return render(UI_MESSAGES["formula-round"]); }, group: "number", args: [] },
  { name: "floor", get label() { return render(UI_MESSAGES["formula-floor"]); }, group: "number", args: [] },
  { name: "ceil", get label() { return render(UI_MESSAGES["formula-ceil"]); }, group: "number", args: [] },
  { name: "abs", get label() { return render(UI_MESSAGES["formula-absolute"]); }, group: "number", args: [] },
  { name: "toFixed", get label() { return render(UI_MESSAGES["formula-fixed-decimals"]); }, group: "number", args: [{ kind: "number", get placeholder() { return render(UI_MESSAGES["formula-places"]); }, value: "0" }] },
  { name: "year", get label() { return render(UI_MESSAGES["formula-year"]); }, group: "date", property: true, args: [] },
  { name: "month", get label() { return render(UI_MESSAGES["formula-month"]); }, group: "date", property: true, args: [] },
  { name: "day", get label() { return render(UI_MESSAGES["formula-day"]); }, group: "date", property: true, args: [] },
  { name: "relative", get label() { return render(UI_MESSAGES["formula-relative-date"]); }, group: "date", args: [] },
  { name: "format", get label() { return render(UI_MESSAGES["formula-format-date"]); }, group: "date", args: [{ kind: "text", get placeholder() { return render(UI_MESSAGES["formula-format"]); }, value: "YYYY-MM-DD" }] },
  { name: "length", get label() { return render(UI_MESSAGES["formula-length"]); }, group: "any", property: true, args: [] },
];

const TRANSFORM_BY_NAME = new Map(TRANSFORMS.map((spec) => [spec.name, spec]));

function isConditional(ast: Ast): ast is Ast & { kind: "call"; args: [Ast, Ast, Ast] } {
  return ast.kind === "call" && ast.name === "if" && ast.args.length === 3;
}

function isConditionAst(ast: Ast): boolean {
  return ast.kind === "binary" && CONDITION_OPS.has(ast.op);
}

function isKnownMember(ast: Ast): boolean {
  if (ast.kind !== "member") return false;
  const spec = TRANSFORM_BY_NAME.get(ast.name);
  if (!spec) return false;
  if (spec.property) return ast.args == null;
  return ast.args != null && ast.args.length === spec.args.length;
}

function isSimpleValueAst(ast: Ast): boolean {
  // A member chain is walked iteratively: the parser builds it in a loop, so it
  // may be thousands of links long within the source cap (og C, I-22).
  let cursor = ast;
  while (cursor.kind === "member") {
    if (!isKnownMember(cursor) || cursor.args?.every(isSimpleValueAst) === false) return false;
    cursor = cursor.object;
  }
  if (cursor.kind === "literal" || cursor.kind === "field" || cursor.kind === "formulaRef") return true;
  if (cursor.kind === "call") return (cursor.name === "now" || cursor.name === "today") && cursor.args.length === 0;
  return false;
}

function isValueAst(ast: Ast): boolean {
  if (isSimpleValueAst(ast)) return true;
  return ast.kind === "binary" && VALUE_OPS.has(ast.op) && isSimpleValueAst(ast.left) && isSimpleValueAst(ast.right);
}

function formulaBuilderCanRenderRoot(ast: Ast): boolean {
  return isConditional(ast) || isConditionAst(ast) || isValueAst(ast);
}

function literalLabel(value: string | number | boolean | null): string {
  if (typeof value === "string") return `"${value}"`;
  return value === null ? t("formula-prose-empty") : String(value);
}

function opLabel(op: BinaryOp): string {
  return OPERATOR_OPTIONS.find((option) => option.op === op)?.label ?? op;
}

function valueLabel(ast: Ast): string {
  switch (ast.kind) {
    case "literal":
      return literalLabel(ast.value);
    case "field":
      return ast.name;
    case "formulaRef":
      return `formula.${ast.name}`;
    case "call":
      return `${ast.name}()`;
    case "member":
      return astToExpr(ast);
    case "binary":
      return `${valueLabel(ast.left)} ${opLabel(ast.op)} ${valueLabel(ast.right)}`;
    case "unary":
      return astToExpr(ast);
  }
}

function parseAstText(text: string): Ast | null {
  const parsed = parseFormula(text.trim());
  return parsed.ok ? parsed.ast : null;
}

function transformAst(object: Ast, spec: TransformSpec, values: readonly string[]): Ast {
  return {
    kind: "member",
    object,
    name: spec.name,
    args: spec.property
      ? null
      : spec.args.map((arg, i): Ast => ({
          kind: "literal",
          value: arg.kind === "number" ? Number(values[i] || 0) : values[i] ?? "",
        })),
  };
}

/** What the raw fields inside the builder do with a key: it goes at once into the text that is kept, while the
 *  builder stays drawn from the expression before it, so the field keeps its caret. */
interface RawTyping {
  readonly box: ReturnType<typeof keptBoxAt>;
  /** `put` places an expression where the field stands. */
  type(text: string, put: (ast: Ast) => void): void;
  /** The builder is drawn from the kept text again; what does not parse is shown as text. */
  end(): void;
  /** `put` only asks for the whole expression: nothing is chosen yet. */
  asking(): boolean;
}
const RawTypingContext = createContext<RawTyping>();
/** Stands for a text that is no expression yet. */
const HOLE = "tine_raw_hole";

export function FormulaEditor(): JSX.Element {
  return (
    <Show when={formulaEditor()} keyed>
      {(target) => <FormulaEditorPopup target={target} />}
    </Show>
  );
}

function FormulaEditorPopup(props: { target: FormulaEditorTarget }): JSX.Element {
  const target = props.target;
  const box = keptBoxAt(target.ownerId, target.schemaPage, (place) => place.kind === "formula" && place.mode === target.mode && place.name === target.name,
    (at) => ({ kind: "formula", at, mode: target.mode, name: target.name, ...(target.mode === "add" ? {} : { saved: target.expr }) }));
  box.open();
  // Another block is under it by now, or none: what is typed is kept, and nothing can be written from here.
  const stands = box.stands();
  createEffect(() => { if (!stands()) closeFormulaEditor(); });
  const draft = () => { const text = box.waiting(); return text?.place.kind === "formula" ? { expr: text.text, name: text.place.typed } : null; };
  const changed = () => { const place = box.waiting()?.place; return place?.kind === "formula" && place.saved !== undefined && place.saved !== target.expr ? "changed" : undefined; };
  const expr = () => draft()?.expr ?? target.expr;
  const name = () => draft()?.name ?? target.name ?? "";
  const keep = (nextExpr: string, nextName: string) =>
    box.type(nextExpr === target.expr && nextName === (target.name ?? "") ? null : nextExpr, target.mode === "add" ? { typed: nextName } : undefined);
  const setName = (next: string) => keep(untrack(expr), next);
  const setExpr = (next: string) => keep(next, untrack(name));
  const initialParsed = (() => {
    const value = untrack(expr).trim();
    if (props.target.mode === "filter" && value === "") return null;
    const parsed = parseFormula(value);
    return parsed.ok ? parsed.ast : null;
  })();
  const [rawMode, setRawMode] = createSignal(initialParsed == null);
  let firstInput: HTMLInputElement | HTMLTextAreaElement | undefined;
  let textarea: HTMLTextAreaElement | undefined;

  const existingNames = createMemo(() => new Set(props.target.formulas.map(([n]) => n)));
  const formulaChips = createMemo(() => props.target.formulas.map(([n]) => `formula.${n}`));
  const modeLabel = () =>
    props.target.mode === "filter" ? t("formula-prose-edit-filter") : props.target.mode === "edit" ? t("formula-prose-edit-formula") : t("formula-prose-add-formula");

  const parse = (source: string): EditorParseResult => {
    const value = source.trim();
    if (props.target.mode === "filter" && value === "") return { ok: true, ast: null };
    return parseFormula(value);
  };
  const parseResult = createMemo(() => parse(expr()));
  // The expression the builder is drawn from: the kept one, or the one before the raw field that has the caret.
  const [before, setBefore] = createSignal<string | null>(null);
  const drawnFrom = createMemo(() => before() ?? expr());
  const drawn = createMemo(() => parse(drawnFrom()));
  let asked = "", asking = false;
  const chooseAst = (next: Ast) => {
    if (asking) { asked = astToExpr(next); return; }
    setBefore(null);
    setExpr(astToExpr(next));
  };
  const typing: RawTyping = {
    box,
    asking: () => asking,
    type(text, put) {
      setBefore(untrack(drawnFrom));
      /** The whole expression with `ast` where the field stands. */
      const whole = (ast: Ast): string => {
        asked = "";
        asking = true;
        try { put(ast); } finally { asking = false; }
        return asked;
      };
      const ast = parseAstText(text), around = whole({ kind: "field", name: HOLE });
      // As it was typed, unless its place in the expression may ask for parentheses.
      setExpr(ast && around !== HOLE ? whole(ast) : around.replace(HOLE, () => text));
    },
    end: () => void setBefore(null),
  };
  const parseError = () => {
    const parsed = parseResult();
    return parsed.ok ? null : parsed.error;
  };
  const nameError = () => {
    if (props.target.mode !== "add") return null;
    const value = name().trim();
    if (!newFormulaNameValid(value)) return "Use lowercase letters, digits, and hyphens.";
    if (existingNames().has(value)) return "A formula with this name already exists.";
    return null;
  };
  const home = (): FormulaEditorHome | null => {
    if (props.target.mode === "edit") return props.target.home ?? null;
    if (props.target.mode === "filter") return docNode(props.target.ownerId) ? { kind: "block", id: props.target.ownerId } : null;
    if (props.target.home) return props.target.home;
    if (docNode(props.target.ownerId)) return { kind: "block", id: props.target.ownerId };
    return props.target.schemaPage ? { kind: "page", name: props.target.schemaPage } : null;
  };
  const canSave = () => propertyHomeEditable(home()) && !nameError() && !parseError();

  const markerLine = () => {
    const err = parseError();
    if (!err) return "";
    const before = expr().slice(0, err.offset);
    const col = before.split("\n").at(-1)?.length ?? 0;
    return `${" ".repeat(col)}^`;
  };
  const ast = () => {
    const parsed = drawn();
    return parsed.ok ? parsed.ast : null;
  };
  const showBuilder = () => !rawMode() && ast() != null;
  const toggleRawMode = () => {
    if (!rawMode()) {
      setRawMode(true);
      queueMicrotask(() => textarea?.focus());
      return;
    }
    const parsed = parseResult();
    if (parsed.ok && parsed.ast) setRawMode(false);
  };

  const insertAtCaret = (text: string) => {
    if (!rawMode()) setRawMode(true);
    const start = textarea?.selectionStart ?? expr().length;
    const end = textarea?.selectionEnd ?? start;
    const next = `${expr().slice(0, start)}${text}${expr().slice(end)}`;
    setExpr(next);
    queueMicrotask(() => {
      textarea?.focus();
      textarea?.setSelectionRange(start + text.length, start + text.length);
    });
  };
  const cancel = () => { box.drop(); closeFormulaEditor(); };
  const save = () => {
    // I-20: the target was opened in this graph; a switch retires it.
    if (formulaEditor() !== props.target) return refuseStaleWrite("The formula");
    if (!canSave()) return;
    const h = home();
    if (!h) return;
    const value = expr().trim();
    if (props.target.mode === "filter") {
      if (h.kind === "block" && box.send(() => setBlockProperty(h.id, "tine.filter", value ? encodeFormulaExpr(value) : null), h)) closeFormulaEditor();
      return;
    }

    const formulaName = props.target.mode === "add" ? name().trim() : props.target.name ?? "";
    if (!formulaName) return;
    const key = `tine.formula.${formulaName}`;
    // A graph-wide rename or restore pauses writes: the typed formula then stays in its open window.
    if (box.send(() => h.kind === "block" ? setBlockProperty(h.id, key, encodeFormulaExpr(value)) : setPageProperty(h.name, key, encodeFormulaExpr(value)), h)) closeFormulaEditor();
  };

  onMount(() => queueMicrotask(() => firstInput?.focus()));

  return (
    <FloatingBox id="formula-editor" at={{ x: props.target.x, y: props.target.y }} tight="lift" veilClass="formula-editor-overlay"
      class="formula-editor" role="dialog" label={modeLabel()} dismiss={closeFormulaEditor}>
      <form
        class="floating-form"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <div class="formula-editor-head">{modeLabel()}</div>
        {box.notice(changed)}
        <Show when={props.target.mode === "add"}>
          <label class="formula-editor-label">
            {t("formula-name")}<input
              data-typed={box.kept}
              class="formula-editor-input"
              classList={{ invalid: !!nameError() }}
              ref={(el) => {
                firstInput = el;
              }}
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
          </label>
          <Show when={nameError()}>
            {(err) => <div class="formula-editor-error">{err()}</div>}
          </Show>
        </Show>
        <div class="formula-editor-label">
          <div class="formula-editor-label-row">
            <span>{t("formula-expression")}</span>
            <button
              type="button"
              class="qb-sort formula-editor-raw-toggle"
              classList={{ active: rawMode() }}
              title={rawMode() ? t("formula-switch-to-visual-formula-builder") : t("formula-edit-raw-formula-text")}
              onClick={toggleRawMode}
            >
              {rawMode() ? t("formula-builder") : t("formula-raw")}
            </button>
          </div>
          <Show
            keyed
            when={showBuilder() && ast()}
            fallback={
              <textarea
                data-typed={box.kept}
                class="formula-editor-textarea"
                classList={{ invalid: !!parseError() }}
                ref={(el) => {
                  textarea = el;
                  if (props.target.mode !== "add") firstInput = el;
                }}
                value={expr()}
                onInput={(e) => setExpr(e.currentTarget.value)}
              />
            }
          >
            {(node) => (<RawTypingContext.Provider value={typing}>
              <FormulaBuilder
                ast={node}
                source={expr()}
                fields={props.target.fields}
                formulas={props.target.formulas}
                onAst={chooseAst}
              />
            </RawTypingContext.Provider>)}
          </Show>
        </div>
        <Show when={parseError()}>
          {(err) => (
            <div class="formula-editor-error">
              <span>{err().message}</span>
              <pre>{markerLine()}</pre>
            </div>
          )}
        </Show>
        <Show when={rawMode()}>
          <div class="formula-editor-hints">
            <For each={props.target.fields}>
              {(field) => (
                <button type="button" class="formula-editor-chip" onClick={() => insertAtCaret(field)}>
                  {field}
                </button>
              )}
            </For>
            <For each={formulaChips()}>
              {(formula) => (
                <button type="button" class="formula-editor-chip" onClick={() => insertAtCaret(formula)}>
                  {formula}
                </button>
              )}
            </For>
            <For each={STDLIB_CHIPS}>
              {(fn) => (
                <button type="button" class="formula-editor-chip" onClick={() => insertAtCaret(fn)}>
                  {fn}
                </button>
              )}
            </For>
          </div>
        </Show>
        <DialogActions
          cancel={<button type="button" class="formula-editor-btn" onClick={cancel}>
            {t("formula-cancel")}</button>}
          primary={<button type="submit" class="formula-editor-btn primary" disabled={!canSave()}>
            {t("formula-save")}</button>} />
      </form>
    </FloatingBox>
  );
}

function FormulaBuilder(props: {
  ast: Ast;
  source: string;
  fields: readonly string[];
  formulas: readonly [string, string][];
  onAst: (ast: Ast) => void;
}): JSX.Element {
  return (
    <div class="formula-builder qb-bar">
      <Show
        when={formulaBuilderCanRenderRoot(props.ast)}
        fallback={<AstRawExpressionFace root source={props.source} onAst={props.onAst} />}
      >
        <RootFormulaFace
          ast={props.ast}
          source={props.source}
          fields={props.fields}
          formulas={props.formulas}
          onAst={props.onAst}
        />
      </Show>
    </div>
  );
}

function RootFormulaFace(props: {
  ast: Ast;
  source: string;
  fields: readonly string[];
  formulas: readonly [string, string][];
  onAst: (ast: Ast) => void;
}): JSX.Element {
  if (isConditional(props.ast)) {
    return (
      <ConditionalFace
        ast={props.ast}
        fields={props.fields}
        formulas={props.formulas}
        onChange={props.onAst}
      />
    );
  }
  if (isConditionAst(props.ast)) {
    return (
      <ConditionFace
        ast={props.ast}
        fields={props.fields}
        formulas={props.formulas}
        onChange={props.onAst}
      />
    );
  }
  if (isValueAst(props.ast)) {
    return (
      <ValueFace
        ast={props.ast}
        fields={props.fields}
        formulas={props.formulas}
        onChange={props.onAst}
      />
    );
  }
  return <AstRawExpressionFace root source={props.source} onAst={props.onAst} />;
}

function ConditionalFace(props: {
  ast: Ast & { kind: "call"; args: [Ast, Ast, Ast] };
  fields: readonly string[];
  formulas: readonly [string, string][];
  onChange: (ast: Ast) => void;
}): JSX.Element {
  const setArg = (index: 0 | 1 | 2, value: Ast) => {
    const args = [...props.ast.args];
    args[index] = value;
    props.onChange({ ...props.ast, args });
  };
  return (
    <div class="formula-builder-if">
      <span class="formula-builder-keyword">{t("formula-if")}</span>
      <ConditionFace
        ast={props.ast.args[0]}
        fields={props.fields}
        formulas={props.formulas}
        onChange={(next) => setArg(0, next)}
      />
      <span class="formula-builder-keyword">{t("formula-then")}</span>
      <ValueFace
        ast={props.ast.args[1]}
        fields={props.fields}
        formulas={props.formulas}
        onChange={(next) => setArg(1, next)}
      />
      <span class="formula-builder-keyword">{t("formula-else")}</span>
      <ValueFace
        ast={props.ast.args[2]}
        fields={props.fields}
        formulas={props.formulas}
        onChange={(next) => setArg(2, next)}
      />
    </div>
  );
}

function ConditionFace(props: {
  ast: Ast;
  fields: readonly string[];
  formulas: readonly [string, string][];
  onChange: (ast: Ast) => void;
}): JSX.Element {
  if (props.ast.kind !== "binary" || !CONDITION_OPS.has(props.ast.op)) {
    return (
      <AstRawExpressionFace
        source={astToExpr(props.ast)}
        onAst={props.onChange}
      />
    );
  }
  // Narrow to the binary node once: TS drops the guard's narrowing inside the
  // closures below (props.ast is a mutable union member), so capture it in a const.
  const ast = props.ast;
  if (ast.op === "&&" || ast.op === "||") {
    const flip = () => props.onChange({ ...ast, op: ast.op === "&&" ? "||" : "&&" });
    return (
      <span class="formula-builder-condition formula-builder-condition-group">
        <ConditionFace
          ast={ast.left}
          fields={props.fields}
          formulas={props.formulas}
          onChange={(left) => props.onChange({ ...ast, left })}
        />
        <button type="button" class="qb-op formula-builder-boolean-op" title={t("formula-toggle-and-or")} onClick={flip}>
          {ast.op === "&&" ? t("formula-condition-and") : t("formula-condition-or")}
        </button>
        <ConditionFace
          ast={ast.right}
          fields={props.fields}
          formulas={props.formulas}
          onChange={(right) => props.onChange({ ...ast, right })}
        />
      </span>
    );
  }
  return (
    <span class="formula-builder-condition">
      <ValueFace
        ast={ast.left}
        fields={props.fields}
        formulas={props.formulas}
        onChange={(left) => props.onChange({ ...ast, left })}
      />
      <OperatorSelect op={ast.op} onChange={(op) => props.onChange({ ...ast, op })} />
      <ValueFace
        ast={ast.right}
        fields={props.fields}
        formulas={props.formulas}
        onChange={(right) => props.onChange({ ...ast, right })}
      />
    </span>
  );
}

function OperatorSelect(props: { op: BinaryOp; onChange: (op: BinaryOp) => void }): JSX.Element {
  return (
    <select
      class="formula-builder-operator"
      value={props.op}
      title={t("formula-operator-label")}
      onChange={(e) => props.onChange(e.currentTarget.value as BinaryOp)}
    >
      <For each={OPERATOR_OPTIONS}>
        {(option) => <option value={option.op}>{option.label}</option>}
      </For>
    </select>
  );
}

function ValueFace(props: {
  ast: Ast;
  fields: readonly string[];
  formulas: readonly [string, string][];
  onChange: (ast: Ast) => void;
}): JSX.Element {
  if (!isValueAst(props.ast)) {
    return <AstRawExpressionFace source={astToExpr(props.ast)} onAst={props.onChange} />;
  }

  const typing = useContext(RawTypingContext)!;
  const [open, setOpen] = createSignal(false);
  let trigger!: HTMLButtonElement;
  const commit = (next: Ast) => {
    props.onChange(next);
    if (!typing.asking()) setOpen(false);
  };

  return (
    <span class="qb-add-wrap formula-builder-value-wrap">
      <button
        ref={(element) => {
          trigger = element;
        }}
        type="button"
        class="qb-chip formula-builder-value-face"
        title={t("formula-edit-formula-value")}
        onClick={(e) => {
          e.stopPropagation();
          setOpen(!open());
        }}
      >
        {valueLabel(props.ast)}
      </button>
      <Show when={open()}>
        <ValuePicker
          ast={props.ast}
          fields={props.fields}
          formulas={props.formulas}
          at={trigger}
          close={() => setOpen(false)}
          onCommit={commit}
        />
      </Show>
    </span>
  );
}

function ValuePicker(props: {
  ast: Ast;
  fields: readonly string[];
  formulas: readonly [string, string][];
  at: Element;
  close: () => void;
  onCommit: (ast: Ast) => void;
}): JSX.Element {
  return (
    <FloatingBox id="formula-picker" veilClass={null} at={props.at} class="qb-picker formula-builder-picker" dismiss={() => props.close()}>
      <div class="qb-picker-title">{t("formula-field")}</div>
      <For each={props.fields}>
        {(field) => (
          <button
            type="button"
            class="qb-menu-item formula-builder-pick-field"
            onClick={() => props.onCommit({ kind: "field", name: field })}
          >
            {field}
          </button>
        )}
      </For>
      <CommitTextInput
        placeholder={t("formula-custom-field")}
        onCommit={(value) => props.onCommit({ kind: "field", name: value })}
      />
      <Show when={props.formulas.length > 0}>
        <div class="qb-divider" />
        <div class="qb-picker-title">{t("formula-formula")}</div>
        <For each={props.formulas}>
          {([formula]) => (
            <button
              type="button"
              class="qb-menu-item formula-builder-pick-formula"
              onClick={() => props.onCommit({ kind: "formulaRef", name: formula })}
            >
              formula.{formula}
            </button>
          )}
        </For>
      </Show>
      <div class="qb-divider" />
      <div class="qb-picker-title">{t("formula-literal")}</div>
      <CommitNumberInput onCommit={(value) => props.onCommit({ kind: "literal", value })} />
      <CommitTextInput
        placeholder={t("formula-text-literal")}
        onCommit={(value) => props.onCommit({ kind: "literal", value })}
      />
      <div class="formula-builder-literal-row">
        <button type="button" class="qb-conn" onClick={() => props.onCommit({ kind: "literal", value: true })}>
          {t("formula-true")}</button>
        <button type="button" class="qb-conn" onClick={() => props.onCommit({ kind: "literal", value: false })}>
          {t("formula-false")}</button>
        <button type="button" class="qb-conn" onClick={() => props.onCommit({ kind: "literal", value: null })}>
          {t("formula-empty")}</button>
      </div>
      <div class="qb-divider" />
      <div class="qb-picker-title">{t("formula-function")}</div>
      <button
        type="button"
        class="qb-menu-item formula-builder-function"
        onClick={() => props.onCommit({ kind: "call", name: "if", args: [{ kind: "literal", value: true }, props.ast, { kind: "literal", value: null }] })}
      >
        {t("formula-if-condition")}</button>
      <button
        type="button"
        class="qb-menu-item formula-builder-function"
        onClick={() => props.onCommit({ kind: "call", name: "isEmpty", args: [props.ast] })}
      >
        {t("formula-is-empty")}</button>
      <button
        type="button"
        class="qb-menu-item formula-builder-function"
        onClick={() => props.onCommit({ kind: "call", name: "now", args: [] })}
      >
        {t("formula-now")}</button>
      <button
        type="button"
        class="qb-menu-item formula-builder-function"
        onClick={() => props.onCommit({ kind: "call", name: "today", args: [] })}
      >
        {t("formula-today")}</button>
      <div class="qb-divider" />
      <div class="qb-picker-title">{t("formula-transform")}</div>
      <For each={TRANSFORMS}>
        {(spec) => <TransformPick object={props.ast} spec={spec} onCommit={props.onCommit} />}
      </For>
      <div class="qb-divider" />
      <div class="qb-picker-title">{t("formula-raw-expression")}</div>
      <RawCommitInput source={astToExpr(props.ast)} onCommit={props.onCommit} />
    </FloatingBox>
  );
}

function CommitTextInput(props: { placeholder: string; onCommit: (value: string) => void }): JSX.Element {
  const [value, setValue] = createSignal("");
  const commit = () => {
    const text = value().trim();
    if (text) props.onCommit(text);
  };
  return (
    <input data-typed="none"
      class="qb-input"
      placeholder={props.placeholder}
      value={value()}
      onInput={(e) => setValue(e.currentTarget.value)}
      onKeyDown={(e) => { if (e.key === "Enter") commit(); }}
    />
  );
}

function CommitNumberInput(props: { onCommit: (value: number) => void }): JSX.Element {
  const [value, setValue] = createSignal("");
  const parsed = () => Number(value());
  const ready = () => value().trim() !== "" && Number.isFinite(parsed());
  const commit = () => {
    if (ready()) props.onCommit(parsed());
  };
  return (
    <input data-typed="none"
      class="qb-input"
      placeholder={t("formula-number-literal")}
      value={value()}
      onInput={(e) => setValue(e.currentTarget.value)}
      onKeyDown={(e) => { if (e.key === "Enter") commit(); }}
    />
  );
}

function TransformPick(props: {
  object: Ast;
  spec: TransformSpec;
  onCommit: (ast: Ast) => void;
}): JSX.Element {
  const [editing, setEditing] = createSignal(false);
  const [values, setValues] = createSignal(props.spec.args.map((arg) => arg.value));
  const ready = () =>
    props.spec.args.every((arg, i) => arg.kind !== "number" || Number.isFinite(Number(values()[i] ?? "")));
  const commit = () => {
    if (!ready()) return;
    props.onCommit(transformAst(props.object, props.spec, values()));
  };
  const pick = () => {
    if (props.spec.args.length === 0) commit();
    else setEditing(true);
  };
  return (
    <Show
      when={editing()}
      fallback={
        <button
          type="button"
          class="qb-menu-item formula-builder-transform"
          onClick={pick}
        >
          {props.spec.label}
        </button>
      }
    >
      <div class="formula-builder-transform-args">
        <div class="formula-builder-transform-title">{props.spec.label}</div>
        <For each={props.spec.args}>
          {(arg, index) => (
            <input data-typed="none"
              class="qb-input"
              placeholder={arg.placeholder}
              value={values()[index()]}
              onInput={(e) => {
                const next = [...values()];
                next[index()] = e.currentTarget.value;
                setValues(next);
              }}
              onKeyDown={(e) => { if (e.key === "Enter") commit(); }}
            />
          )}
        </For>
        <button type="button" class="qb-commit" disabled={!ready()} onClick={commit}>
          {t("formula-apply")}</button>
      </div>
    </Show>
  );
}

/** Parse/commit state shared by the full raw input and inline face. */
function createAstCommit(source: () => string, put: (ast: Ast) => void, done?: (ast: Ast) => void) {
  const typing = useContext(RawTypingContext)!;
  const [value, setValue] = createSignal(source());
  const [error, setError] = createSignal<string | null>(null);
  createEffect(() => {
    setValue(source());
    setError(null);
  });
  onCleanup(typing.end);
  const type = (text: string) => { setValue(text); typing.type(text, put); };
  const commit = () => {
    const ast = parseAstText(value());
    if (!ast) { setError("Invalid expression"); return false; }
    // What was typed is already in the kept expression.
    if (done) done(ast); else typing.end();
    return true;
  };
  /** The field is left. One that nobody typed in changes nothing. */
  const leave = () => { if (value() === source() || !commit()) typing.end(); };
  return { value, type, error, commit, leave, kept: typing.box.kept };
}

function RawCommitInput(props: { source: string; onCommit: (ast: Ast) => void }): JSX.Element {
  const put = (ast: Ast) => props.onCommit(ast);
  const field = createAstCommit(() => props.source, put, put);
  return (
    <div class="formula-builder-raw-commit">
      <input
        data-typed={field.kept}
        class="qb-input formula-builder-raw-input"
        classList={{ invalid: !!field.error() }}
        value={field.value()}
        onInput={(e) => field.type(e.currentTarget.value)}
        onKeyDown={(e) => { if (e.key === "Enter") field.commit(); }}
        onBlur={field.leave}
      />
      <Show when={field.error()}>
        {(message) => <div class="formula-builder-raw-error">{message()}</div>}
      </Show>
    </div>
  );
}

/** `root`: the field is the whole expression, and stays as it is typed. */
function AstRawExpressionFace(props: { source: string; root?: boolean; onAst: (ast: Ast) => void }): JSX.Element {
  const field = createAstCommit(() => props.source, (ast) => props.onAst(ast));
  return (
    <span class="formula-builder-raw-face qb-chip-raw" classList={{ "formula-builder-root-raw": props.root }}>
      <input
        data-typed={field.kept}
        class="formula-builder-raw-inline"
        classList={{ invalid: !!field.error() }}
        value={field.value()}
        onInput={(e) => field.type(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            field.commit();
          }
        }}
        onBlur={field.leave}
      />
    </span>
  );
}
