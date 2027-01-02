const NAP = 1;

globalThis.performance ??= { now, timeOrigin: 0 };
globalThis.console = { log(){}, warn(...a){print("warn " + a)}, error(...a){print("console " + a)} };
globalThis.TextDecoder = class { decode(b) { if (!b) return ""; let s = ""; for (let i = 0; i < b.length;) { let c = b[i++]; if (c >= 0xf0) c = (c & 7) << 18 | (b[i++] & 63) << 12 | (b[i++] & 63) << 6 | b[i++] & 63; else if (c >= 0xe0) c = (c & 15) << 12 | (b[i++] & 63) << 6 | b[i++] & 63; else if (c >= 0xc0) c = (c & 31) << 6 | b[i++] & 63; s += String.fromCodePoint(c); } return s; } };
globalThis.TextEncoder = class { encode(s) { const o = []; for (const ch of s) { const c = ch.codePointAt(0); if (c < 128) o.push(c); else if (c < 2048) o.push(c >> 6 | 192, c & 63 | 128); else if (c < 65536) o.push(c >> 12 | 224, c >> 6 & 63 | 128, c & 63 | 128); else o.push(c >> 18 | 240, c >> 12 & 63 | 128, c >> 6 & 63 | 128, c & 63 | 128); } return new Uint8Array(o); } encodeInto(s, v) { const b = this.encode(s); v.set(b); return { read: s.length, written: b.length }; } };
function fresh() {
/* @ts-self-types="./near.d.ts" */

/**
 * `Near` for TypeScript. Everything goes over as JSON; see `Near` for what the calls mean.
 */
class Window {
__destroy_into_raw() {
                const ptr = this.__wbg_ptr;
this.__wbg_ptr = 0;
WindowFinalization.unregister(this);
return ptr;
            }
            free() {
                const ptr = this.__destroy_into_raw();
                wasm.__wbg_window_free(ptr, 0);
            }
            /**
 * @returns {Shown}
 */
answers_stand() {
const ret = wasm.window_answers_stand(this.__wbg_ptr);
return ret;
}
/**
 * @returns {Arrow | null}
 */
arrow() {
const ret = wasm.window_arrow(this.__wbg_ptr);
return ret;
}
/**
 * @param {boolean} by_command
 * @returns {Begun | null}
 */
begun(by_command) {
const ret = wasm.window_begun(this.__wbg_ptr, by_command);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @returns {Children[]}
 */
children(section, blocks) {
const ret = wasm.window_children(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {Caret} at
 * @returns {CodeHere | null}
 */
code_at(at) {
const ret = wasm.window_code_at(this.__wbg_ptr, at);
return ret;
}
/**
 * @param {number} section
 * @param {Letters} first
 * @returns {string | null}
 */
code_in(section, first) {
const ret = wasm.window_code_in(this.__wbg_ptr, section, first);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @returns {Copied | null}
 */
copied(section, blocks) {
const ret = wasm.window_copied(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {PageName} name
 * @returns {Day | null}
 */
day_named(name) {
const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_day_named(this.__wbg_ptr, ptr0, len0);
return ret;
}
/**
 * @returns {Embed[]}
 */
embeds() {
const ret = wasm.window_embeds(this.__wbg_ptr);
return ret;
}
/**
 * @param {Holding | null} stopped
 * @returns {Shown}
 */
end_find(stopped) {
const ret = wasm.window_end_find(this.__wbg_ptr, stopped);
return ret;
}
/**
 * @param {Caret} at
 * @param {number} to
 * @param {string} text
 * @returns {boolean}
 */
ends_code(at, to, text) {
const val2 = +to;
const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_ends_code(this.__wbg_ptr, at, val2, ptr0, len0);
return ret !== 0;
}
/**
 * @param {number} section
 * @param {number} block
 * @param {Moment} now
 * @returns {Done}
 */
enter(section, block, now) {
const ret = wasm.window_enter(this.__wbg_ptr, section, block, now);
return ret;
}
/**
 * @param {readonly number[]} sections
 * @param {Sought} sought
 * @param {Caret | null} from
 * @returns {Matches}
 */
find(sections, sought, from) {
const ret = wasm.window_find(this.__wbg_ptr, sections, sought, from);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} shut
 * @param {BlockId[]} open
 * @returns {Shown}
 */
fold_here(section, shut, open) {
const ret = wasm.window_fold_here(this.__wbg_ptr, section, shut, open);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @param {Folding} how
 * @param {boolean} shuts_root
 * @returns {What | null}
 */
folding(section, blocks, how, shuts_root) {
const ret = wasm.window_folding(this.__wbg_ptr, section, blocks, how, shuts_root);
return ret;
}
/**
 * @param {Caret | null} to
 * @param {Moment} now
 * @returns {Done}
 */
go(to, now) {
const ret = wasm.window_go(this.__wbg_ptr, to, now);
return ret;
}
/**
 * @param {number | null | undefined} section
 * @param {Stamped} place
 * @param {boolean} in_turn
 * @param {Moment} now
 * @returns {Done | null}
 */
go_to(section, place, in_turn, now) {
const ret = wasm.window_go_to(this.__wbg_ptr, isLikeNone(section) ? Number.MAX_SAFE_INTEGER : (section) >>> 0, place, in_turn, now);
return ret;
}
/**
 * Takes the JSON as it came over the channel: a page can be large.
 * @param {string} news
 * @returns {Shown}
 */
hear(news) {
const ptr0 = passStringToWasm0(news, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_hear(this.__wbg_ptr, ptr0, len0);
return ret;
}
/**
 * @param {number} section
 */
hide(section) {
wasm.window_hide(this.__wbg_ptr, section);
}
/**
 * @param {number} section
 * @param {number} block
 */
hold(section, block) {
wasm.window_hold(this.__wbg_ptr, section, block);
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @returns {GivenId[] | null}
 */
ids(section, blocks) {
const ret = wasm.window_ids(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {BlockId} block
 * @returns {boolean}
 */
is_numbered(block) {
const ret = wasm.window_is_numbered(this.__wbg_ptr, block);
return ret !== 0;
}
/**
 * @param {BlockId} block
 * @returns {boolean | undefined}
 */
is_table(block) {
const ret = wasm.window_is_table(this.__wbg_ptr, block);
return ret === 0xFFFFFF ? undefined : ret !== 0;
}
/**
 * @returns {number}
 */
last_number() {
const ret = wasm.window_last_number(this.__wbg_ptr);
return ret;
}
/**
 * @param {number} section
 * @param {readonly BlockId[]} blocks
 * @returns {Shown}
 */
leave_out(section, blocks) {
const ret = wasm.window_leave_out(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {boolean} _new
 * @returns {Part | null}
 */
list_signs(_new) {
const ret = wasm.window_list_signs(this.__wbg_ptr, _new);
return ret;
}
/**
 * @param {number} block
 * @param {number | null} [section]
 * @returns {Mark[]}
 */
marks(block, section) {
const ret = wasm.window_marks(this.__wbg_ptr, block, isLikeNone(section) ? Number.MAX_SAFE_INTEGER : (section) >>> 0);
return ret;
}
/**
 * @param {Hello} hello
 */
constructor(hello) {
const ret = wasm.window_new(hello);
this.__wbg_ptr = ret;
WindowFinalization.register(this, this.__wbg_ptr, this);
return this;
}
/**
 * @param {number} section
 * @param {number} block
 * @param {Moment} now
 * @returns {Done}
 */
open_embed(section, block, now) {
const ret = wasm.window_open_embed(this.__wbg_ptr, section, block, now);
return ret;
}
/**
 * @param {number} section
 * @param {number | null} [levels]
 * @returns {Shown}
 */
open_levels(section, levels) {
const ret = wasm.window_open_levels(this.__wbg_ptr, section, isLikeNone(levels) ? 0xFFFFFF : levels);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId} block
 * @returns {OwnTemplate | null}
 */
own_template(section, block) {
const ret = wasm.window_own_template(this.__wbg_ptr, section, block);
return ret;
}
/**
 * @param {number} section
 * @returns {SectionPage | null}
 */
page(section) {
const ret = wasm.window_page(this.__wbg_ptr, section);
return ret;
}
/**
 * @returns {PageId[]}
 */
pages() {
const ret = wasm.window_pages(this.__wbg_ptr);
return ret;
}
/**
 * @param {Caret} at
 * @param {number} to
 * @returns {Part | null}
 */
part(at, to) {
const ret = wasm.window_part(this.__wbg_ptr, at, to);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @param {Brought} brought
 * @returns {What | null}
 */
pasted_behind(section, blocks, brought) {
const ret = wasm.window_pasted_behind(this.__wbg_ptr, section, blocks, brought);
return ret;
}
/**
 * @param {Caret} at
 * @param {number} to
 * @param {Brought} brought
 * @returns {Pastes | null}
 */
pasted(at, to, brought) {
const ret = wasm.window_pasted(this.__wbg_ptr, at, to, brought);
return ret;
}
/**
 * @param {Stamped} place
 * @returns {Caret | null}
 */
place_of(place) {
const ret = wasm.window_place_of(this.__wbg_ptr, place);
return ret;
}
/**
 * @param {number} section
 * @returns {Print | null}
 */
print(section) {
const ret = wasm.window_print(this.__wbg_ptr, section);
return ret;
}
/**
 * @param {number} section
 * @param {number} block
 * @param {Uint32Array | number[] | null} [parts]
 * @returns {Shown}
 */
put_under(section, block, parts) {
const val2 = +section;
const val3 = +block;
var ptr0 = isLikeNone(parts) ? 0 : passArray32ToWasm0(parts, wasm.__wbindgen_malloc);
var len0 = WASM_VECTOR_LEN;
const ret = wasm.window_put_under(this.__wbg_ptr, val2, val3, ptr0, len0);
return ret;
}
/**
 * @param {number} section
 * @returns {QueryRow[]}
 */
queries(section) {
const ret = wasm.window_queries(this.__wbg_ptr, section);
return ret;
}
/**
 * @param {Caret} row
 * @param {string} text
 * @param {number | null | undefined} composition
 * @param {Moment} now
 * @returns {Done}
 */
reads(row, text, composition, now) {
const val2 = +(isLikeNone(composition) ? Number.MAX_SAFE_INTEGER : (composition) >>> 0);
const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_reads(this.__wbg_ptr, row, ptr0, len0, val2, now);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @param {boolean} whole
 * @returns {string | undefined}
 */
references(section, blocks, whole) {
const ret = wasm.window_references(this.__wbg_ptr, section, blocks, whole);
let v1;
if (ret[0] !== 0) {
v1 = getStringFromWasm0(ret[0], ret[1]);
wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
}
return v1;
}
/**
 * @returns {Shown}
 */
release() {
const ret = wasm.window_release(this.__wbg_ptr);
return ret;
}
/**
 * @param {readonly Match[]} places
 * @param {string} text
 * @returns {What | null}
 */
replacing(places, text) {
const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_replacing(this.__wbg_ptr, places, ptr0, len0);
return ret;
}
/**
 * @param {number} section
 * @param {number} block
 * @returns {BlockId | null}
 */
row_for(section, block) {
const ret = wasm.window_row_for(this.__wbg_ptr, section, block);
return ret;
}
/**
 * @param {number} section
 * @returns {Row[]}
 */
rows(section) {
const ret = wasm.window_rows(this.__wbg_ptr, section);
return ret;
}
/**
 * @param {Search} search
 * @param {PageName} old
 * @param {PageName} _new
 * @returns {Search}
 */
search_renamed(search, old, _new) {
let ptr0, len0, ptr1, len1;
try {
ptr0 = passStringToWasm0(old, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len0 = WASM_VECTOR_LEN;
ptr1 = passStringToWasm0(_new, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len1 = WASM_VECTOR_LEN;
} catch (e) {
if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
throw e;
}
const ret = wasm.window_search_renamed(this.__wbg_ptr, search, ptr0, len0, ptr1, len1);
return ret;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @returns {Seen[]}
 */
seen(section, blocks) {
const ret = wasm.window_seen(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {Caret} to
 * @param {number} anchor
 * @param {Moment} now
 * @returns {Done}
 */
select(to, anchor, now) {
const ret = wasm.window_select(this.__wbg_ptr, to, anchor, now);
return ret;
}
/**
 * @param {number} page
 * @param {number} block
 * @returns {number}
 */
show_as_there(page, block) {
const ret = wasm.window_show_as_there(this.__wbg_ptr, page, block);
return ret >>> 0;
}
/**
 * @param {number} page
 * @param {number} block
 * @returns {number}
 */
show_block(page, block) {
const ret = wasm.window_show_block(this.__wbg_ptr, page, block);
return ret >>> 0;
}
/**
 * @param {number} page
 * @returns {number}
 */
show(page) {
const ret = wasm.window_show(this.__wbg_ptr, page);
return ret >>> 0;
}
/**
 * @param {readonly Holding[]} rows
 * @param {boolean} with_all
 * @param {boolean} instead
 * @returns {Shown}
 */
show_for_find(rows, with_all, instead) {
const ret = wasm.window_show_for_find(this.__wbg_ptr, rows, with_all, instead);
return ret;
}
/**
 * @param {number} page
 * @param {number} nth
 * @param {Print} print
 * @param {GivenId | null} id
 * @returns {number}
 */
show_sought(page, nth, print, id) {
const ret = wasm.window_show_sought(this.__wbg_ptr, page, nth, print, id);
return ret >>> 0;
}
/**
 * Only the words of this block, to write in a cell of a table.
 * @param {number} page
 * @param {number} block
 * @returns {number}
 */
show_words(page, block) {
const ret = wasm.window_show_words(this.__wbg_ptr, page, block);
return ret >>> 0;
}
/**
 * @param {number} section
 * @param {BlockId[]} blocks
 * @returns {BlockId[]}
 */
signed(section, blocks) {
const ret = wasm.window_signed(this.__wbg_ptr, section, blocks);
return ret;
}
/**
 * @param {number} block
 * @param {number | null} [section]
 * @returns {Slot[]}
 */
slots(block, section) {
const ret = wasm.window_slots(this.__wbg_ptr, block, isLikeNone(section) ? Number.MAX_SAFE_INTEGER : (section) >>> 0);
return ret;
}
/**
 * @returns {Source[]}
 */
sought() {
const ret = wasm.window_sought(this.__wbg_ptr);
return ret;
}
/**
 * @param {Caret} at
 * @param {number | null} [anchor]
 * @returns {Stamped | null}
 */
stamped(at, anchor) {
const ret = wasm.window_stamped(this.__wbg_ptr, at, isLikeNone(anchor) ? Number.MAX_SAFE_INTEGER : (anchor) >>> 0);
return ret;
}
/**
 * @param {number} section
 * @param {Letters} letters
 * @returns {[Caret, number] | null}
 */
stands(section, letters) {
const ret = wasm.window_stands(this.__wbg_ptr, section, letters);
return ret;
}
/**
 * @param {Caret} at
 * @param {number} to
 * @param {string} text
 * @param {number | null | undefined} composition
 * @param {Moment} now
 * @returns {Done}
 */
typed(at, to, text, composition, now) {
const val2 = +to;
const val3 = +(isLikeNone(composition) ? Number.MAX_SAFE_INTEGER : (composition) >>> 0);
const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.window_typed(this.__wbg_ptr, at, val2, ptr0, len0, val3, now);
return ret;
}
/**
 * @returns {Submission[]}
 */
unanswered() {
const ret = wasm.window_unanswered(this.__wbg_ptr);
return ret;
}
/**
 * @returns {Waiting[]}
 */
waiting() {
const ret = wasm.window_waiting(this.__wbg_ptr);
return ret;
}
/**
 * @returns {Shown}
 */
waits_no_longer() {
const ret = wasm.window_waits_no_longer(this.__wbg_ptr);
return ret;
}
/**
 * @param {number} section
 * @param {number | null} [block]
 * @returns {Waypoint[]}
 */
way(section, block) {
const ret = wasm.window_way(this.__wbg_ptr, section, !isLikeNone(block), isLikeNone(block) ? 0 : block);
return ret;
}
/**
 * @param {number} section
 * @param {number} root
 * @returns {Shown}
 */
widen(section, root) {
const ret = wasm.window_widen(this.__wbg_ptr, section, root);
return ret;
}
/**
 * @param {What} what
 * @param {Expects} expects
 * @param {number | null | undefined} section
 * @param {BlockId[]} selected
 * @param {Moment} now
 * @returns {Done}
 */
wish(what, expects, section, selected, now) {
const ret = wasm.window_wish(this.__wbg_ptr, what, expects, isLikeNone(section) ? Number.MAX_SAFE_INTEGER : (section) >>> 0, selected, now);
return ret;
}
/**
 * @param {number} section
 * @param {Moment} now
 * @returns {Done}
 */
write_at_end(section, now) {
const ret = wasm.window_write_at_end(this.__wbg_ptr, section, now);
return ret;
}
}
if (Symbol.dispose) Window.prototype[Symbol.dispose] = Window.prototype.free;

/**
 * The query that finds the pages which arrange it.
 * @returns {QueryText}
 */
function arrangesToday() {
const ret = wasm.arrangesToday();
return ret;
}

/**
 * Does it begin with what was typed, or one of its parts after a slash (Q44)?
 * @param {string} text
 * @param {string} typed
 * @returns {boolean}
 */
function begins(text, typed) {
let ptr0, len0, ptr1, len1;
try {
ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len0 = WASM_VECTOR_LEN;
ptr1 = passStringToWasm0(typed, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len1 = WASM_VECTOR_LEN;
} catch (e) {
if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
throw e;
}
const ret = wasm.begins(ptr0, len0, ptr1, len1);
return ret !== 0;
}

/**
 * What a day is called as a page, by a pattern of the settings file.
 * @param {Day} day
 * @param {string} pattern
 * @returns {string}
 */
function dayTitle(day, pattern) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(pattern, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.dayTitle(day, ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * Does a name have in it what was typed? As the core's `Names` has it, but that accents never count.
 * @param {string} name
 * @param {string} typed
 * @returns {boolean}
 */
function fits(name, typed) {
let ptr0, len0, ptr1, len1;
try {
ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len0 = WASM_VECTOR_LEN;
ptr1 = passStringToWasm0(typed, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len1 = WASM_VECTOR_LEN;
} catch (e) {
if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
throw e;
}
const ret = wasm.fits(ptr0, len0, ptr1, len1);
return ret !== 0;
}

/**
 * Of what stands in the page, or of a new one.
 * @param {string} said
 * @returns {GivenId}
 */
function givenId(said) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(said, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.givenId(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * For lists of the window's own. Do all the words that were typed stand in it, as parts of words?
 * @param {string} text
 * @param {string} typed
 * @returns {boolean}
 */
function holds(text, typed) {
let ptr0, len0, ptr1, len1;
try {
ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len0 = WASM_VECTOR_LEN;
ptr1 = passStringToWasm0(typed, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len1 = WASM_VECTOR_LEN;
} catch (e) {
if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
throw e;
}
const ret = wasm.holds(ptr0, len0, ptr1, len1);
return ret !== 0;
}

/**
 * As it is written in a file.
 * @param {GivenId} id
 * @returns {string}
 */
function idAsWritten(id) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.idAsWritten(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * @param {Looks} looks
 * @param {boolean} of_pages
 * @param {LookChange} change
 * @returns {Looks}
 */
function looksWith(looks, of_pages, change) {
const ret = wasm.looksWith(looks, of_pages, change);
return ret;
}

/**
 * Two spellings of which this is the same are one name. Of an alias, or of a day written in another way, only the core knows.
 * @param {PageName} name
 * @returns {string}
 */
function nameKey(name) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.nameKey(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * Of what was typed, or of what a link in the page says.
 * @param {string} typed
 * @returns {PageName}
 */
function pageName(typed) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(typed, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.pageName(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * What was typed, as the name of a property: it is one with every other spelling of it.
 * @param {string} name
 * @returns {PropertyName}
 */
function propertyName(name) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.propertyName(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * As it is shown.
 * @param {PageName | PropertyName} name
 * @returns {string}
 */
function said(name) {
let deferred2_0;
let deferred2_1;
try {
const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.said(ptr0, len0);
deferred2_0 = ret[0];
deferred2_1 = ret[1];
return getStringFromWasm0(ret[0], ret[1]);
} finally {
wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
}
}

/**
 * What this query asks, in plain words if they say it all.
 * @param {string} text
 * @param {Language} language
 * @returns {SearchFor}
 */
function searchFor(text, language) {
const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
const len0 = WASM_VECTOR_LEN;
const ret = wasm.searchFor(ptr0, len0, language);
return ret;
}

/**
 * The query that asks the same.
 * @param {SearchFor} asks
 * @returns {{ text: string, language: Language }}
 */
function searchText(asks) {
const ret = wasm.searchText(asks);
return ret;
}

/**
 * What shows with today where no page arranges it (06).
 * @param {Settings} settings
 * @param {string} due
 * @param {string} overdue
 * @returns {TodaySection[]}
 */
function sectionsOfToday(settings, due, overdue) {
let ptr0, len0, ptr1, len1;
try {
ptr0 = passStringToWasm0(due, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len0 = WASM_VECTOR_LEN;
ptr1 = passStringToWasm0(overdue, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
len1 = WASM_VECTOR_LEN;
} catch (e) {
if (ptr1) { wasm.__wbindgen_free(ptr1, len1 * 1, 1); }
if (ptr0) { wasm.__wbindgen_free(ptr0, len0 * 1, 1); }
throw e;
}
const ret = wasm.sectionsOfToday(settings, ptr0, len0, ptr1, len1);
return ret;
}
function __wbg_get_imports() {
            const import0 = {
            __proto__: null,
        __wbg___wbindgen_is_undefined_d7900680c4b516fa: function(arg0) {
const ret = arg0 === undefined;
return ret;
},
__wbg___wbindgen_string_get_79aced79d7fa0b56: function(arg0, arg1) {
const obj = arg1;
const ret = typeof(obj) === 'string' ? obj : undefined;
var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
var len1 = WASM_VECTOR_LEN;
getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
},
__wbg___wbindgen_throw_a69a1cfc42edeaa0: function(arg0, arg1) {
throw new Error(getStringFromWasm0(arg0, arg1));
},
__wbg_error_3678e6bd4e3c60dc: function(arg0, arg1) {
console.error(getStringFromWasm0(arg0, arg1));
},
__wbg_parse_bec202ef049d30e3: function() { return handleError(function (arg0, arg1) {
const ret = JSON.parse(getStringFromWasm0(arg0, arg1));
return ret;
}, arguments); },
__wbg_set_3912bdb7f7ef34c4: function() { return handleError(function (arg0, arg1, arg2) {
const ret = Reflect.set(arg0, arg1, arg2);
return ret;
}, arguments); },
__wbg_static_accessor_GLOBAL_5b59c807dad946c8: function() {
const ret = typeof global === 'undefined' ? undefined : global;
return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
},
__wbg_static_accessor_GLOBAL_THIS_50347cf7bb427660: function() {
const ret = typeof globalThis === 'undefined' ? undefined : globalThis;
return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
},
__wbg_static_accessor_SELF_88fdba72e177fcf4: function() {
const ret = typeof self === 'undefined' ? undefined : self;
return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
},
__wbg_static_accessor_WINDOW_7cd050778d82f47e: function() {
const ret = typeof window === 'undefined' ? undefined : window;
return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
},
__wbg_stringify_ccda0a9728d9522a: function() { return handleError(function (arg0) {
const ret = JSON.stringify(arg0);
return ret;
}, arguments); },
__wbindgen_generic_0000000000000001: function(arg0) {
// Cast intrinsic for `F64 -> Externref`.
const ret = arg0;
return ret;
},
__wbindgen_generic_0000000000000002: function(arg0, arg1) {
// Cast intrinsic for `Ref(String) -> Externref`.
const ret = getStringFromWasm0(arg0, arg1);
return ret;
},
__wbindgen_init_externref_table: function() {
const table = wasm.__wbindgen_externrefs;
table.set(0, undefined);
table.set(1024, undefined);
table.set(1025, null);
table.set(1026, true);
table.set(1027, false);
},
};
        return {
            __proto__: null,
            "./near_bg.js": import0,
        };
}

const WindowFinalization = (typeof FinalizationRegistry === 'undefined')
? { register: () => {}, unregister: () => {} }
: new FinalizationRegistry(ptr => wasm.__wbg_window_free(ptr, 1));

function addToExternrefTable0(obj) {
                    const idx = wasm.__externref_table_alloc();
                    wasm.__wbindgen_externrefs.set(idx, obj);
                    return idx;
                }

let cachedDataViewMemory0 = null;
                function getDataViewMemory0() {
                    if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
                        cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
                    }
                    return cachedDataViewMemory0;
                }

function getStringFromWasm0(ptr, len) {
                    ptr = ptr >>> 0;
                    if (len <= 12) {
                        const mem = getUint8ArrayMemory0();
                        const end = ptr + len;
                        let str = '';
                        let i = ptr;
                        for (; i + 4 <= end; i += 4) {
                            const a = mem[i], b = mem[i + 1], c = mem[i + 2], d = mem[i + 3];
                            if ((a | b | c | d) > 0x7F) break;
                            str += String.fromCharCode(a, b, c, d);
                        }
                        for (; i < end; i++) {
                            if (mem[i] > 0x7F) break;
                            str += String.fromCharCode(mem[i]);
                        }
                        if (i === end) return str;
                    }
                    return decodeText(getUint8ArrayMemory0().subarray(ptr, ptr + len));
                }

let cachedUint32ArrayMemory0 = null;
                function getUint32ArrayMemory0() {
                    if (cachedUint32ArrayMemory0 === null || cachedUint32ArrayMemory0.byteLength === 0) {
                        cachedUint32ArrayMemory0 = new Uint32Array(wasm.memory.buffer);
                    }
                    return cachedUint32ArrayMemory0;
                }

let cachedUint8ArrayMemory0 = null;
                function getUint8ArrayMemory0() {
                    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
                        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
                    }
                    return cachedUint8ArrayMemory0;
                }

function handleError(f, args) {
                            try {
                                return f.apply(this, args);
                            } catch (e) {
                                const idx = addToExternrefTable0(e);
                                wasm.__wbindgen_exn_store(idx);
                                return null;
                            }
                        }

function isLikeNone(x) {
                return x === undefined || x === null;
            }

function passArray32ToWasm0(arg, malloc) {
                    const ptr = malloc(arg.length * 4, 4) >>> 0;
                    getUint32ArrayMemory0().set(arg, ptr / 4);
                    WASM_VECTOR_LEN = arg.length;
                    return ptr;
                }

function passStringToWasm0(arg, malloc, realloc) {
                    if (realloc === undefined) {
                    const buf = cachedTextEncoder.encode(arg);
                    const ptr = malloc(buf.length, 1) >>> 0;
                    getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
                    WASM_VECTOR_LEN = buf.length;
                    return ptr;
                }

                let len = arg.length;
                let ptr = malloc(len, 1) >>> 0;

                const mem = getUint8ArrayMemory0();

                let offset = 0;

                for (; offset < len; offset++) {
                    const code = arg.charCodeAt(offset);
                    if (code > 0x7F) break;
                    mem[ptr + offset] = code;
                }
            if (offset !== len) {
                        if (offset !== 0) {
                            arg = arg.slice(offset);
                        }
                        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
                        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
                        const ret = cachedTextEncoder.encodeInto(arg, view);
                        
                        offset += ret.written;
                        ptr = realloc(ptr, len, offset, 1) >>> 0;
                    }

                    WASM_VECTOR_LEN = offset;
                    return ptr;
                }

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
cachedTextDecoder.decode();
                        const MAX_SAFARI_DECODE_BYTES = 2146435072;
                        let numBytesDecoded = 0;
                        function decodeText(bytes) {
                            numBytesDecoded += bytes.length;
                            if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
                                cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
                                cachedTextDecoder.decode();
                                numBytesDecoded = bytes.length;
                            }
                            return cachedTextDecoder.decode(bytes);
                        }

const cachedTextEncoder = new TextEncoder();

                        if (!('encodeInto' in cachedTextEncoder)) {
                            cachedTextEncoder.encodeInto = function (arg, view) {
                const buf = cachedTextEncoder.encode(arg);
                view.set(buf);
                return {
                    read: arg.length,
                    written: buf.length
                };
            };
                        }

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
            function __wbg_finalize_init(instance, module) {
                wasmInstance = instance;
                wasm = instance.exports;
                wasmModule = module;
                cachedDataViewMemory0 = null;
cachedUint32ArrayMemory0 = null;
cachedUint8ArrayMemory0 = null;
wasm.__wbindgen_start();
return wasm;
            }

            async function __wbg_load(module, imports) {
                if (typeof Response === 'function' && module instanceof Response) {
                    if (!module.ok) {
                        throw new Error(`failed to fetch Wasm: ${module.status} ${module.statusText} fetching '${module.url}'`);
                    }

                    if (typeof WebAssembly.instantiateStreaming === 'function') {
                        try {
                            return await WebAssembly.instantiateStreaming(module, imports);
                        } catch (e) {
                            const validResponse = expectedResponseType(module.type);

                            if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                                console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                            } else { throw e; }
                        }
                    }

                    const bytes = await module.arrayBuffer();
                    return await WebAssembly.instantiate(bytes, imports);
                } else {
                    const instance = await WebAssembly.instantiate(module, imports);

                    if (instance instanceof WebAssembly.Instance) {
                        return { instance, module };
                    } else {
                        return instance;
                    }
                }

                function expectedResponseType(type) {
                    switch (type) {
                        case 'basic': case 'cors': case 'default': return true;
                    }
                    return false;
                }
            }

            function initSync(module) {
                if (wasm !== undefined) return wasm;

                
                if (module !== undefined) {
                    if (Object.getPrototypeOf(module) === Object.prototype) {
                        ({module} = module)
                    } else {
                        console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
                    }
                }

                const imports = __wbg_get_imports();
                if (!(module instanceof WebAssembly.Module)) {
                    module = new WebAssembly.Module(module);
                }
                const instance = new WebAssembly.Instance(module, imports);
                return __wbg_finalize_init(instance, module);
            }

            let __wbg_init_promise;
            async function __wbg_init(module_or_path) {
                if (wasm !== undefined) return wasm;
                if (__wbg_init_promise === undefined) {
                    __wbg_init_promise = __wbg_init_once(module_or_path);
                    __wbg_init_promise.catch(() => { __wbg_init_promise = undefined; });
                }
                return __wbg_init_promise;
            }

            async function __wbg_init_once(module_or_path) {
                
                if (module_or_path !== undefined) {
                    if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
                        ({module_or_path} = module_or_path)
                    } else {
                        console.warn('using deprecated parameters for the initialization function; pass a single object instead')
                    }
                }

                if (module_or_path === undefined) {
                            module_or_path = new URL('near_bg.wasm', '');
                        }
                const imports = __wbg_get_imports();

                if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
                    module_or_path = fetch(module_or_path);
                }

                const { instance, module } = await __wbg_load(await module_or_path, imports);

                return __wbg_finalize_init(instance, module);
            }
            

return { initSync, Window };
}
const calls = JSON.parse(CALLS).map(([n, g]) => [n, g]);
let fell = 0, answers;
for (let r = 0; r < ROUNDS; r++) {
  let i = 0, w, got = 0;
  try {
    const near = fresh();
    near.initSync({ module: new Uint8Array(WASM) });
    for (const [name, given] of calls) {
      const args = JSON.parse(given);
      if (name === "new") w = new near.Window(...args);
      else { const a = w[name](...args); got += JSON.stringify(a ?? null).length; }
      if (name === "typed") nap(NAP);
      i++;
    }
    answers ??= got;
    if (answers !== got) print("round " + r + " other answers " + got + " not " + answers);
  } catch (e) { fell++; print("FELL round " + r + " call " + i + " " + calls[i][0] + ": " + e + " " + (e.stack || "").split("\n").slice(0, 6).join(" | ").slice(0, 700)); }
}
print("rounds " + ROUNDS + " fell " + fell + " answers " + answers);
