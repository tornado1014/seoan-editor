// @vitest-environment jsdom
// 쪽 위 편집(WYSIWYG) 흐름: 쪽을 눌러 커서 → 치면 바로 보이고 0.4초 뒤 문단 고침 한 번 → 엔터 = 문단 나누기 →
// 문단 첫머리 Backspace = 앞 문단에 붙이기. 다시 굽는 동안 친 키는 버리지 않는다. 백엔드는 가짜다.
import { beforeEach, describe, expect, test, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import type { EditorViewDto, PlannedImageDto, PlannedPageDto } from './contracts';
import { AUTOSAVE_MS, mountEditor } from './editor';
import { basisDraft, goTarget, toCsv } from './text';
import { sectionOf } from './editor-view';
import { SUBMIT_GROUPS } from './review-dialogs';
import tourSource from './tour.ts?raw';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('./figure-editor', () => ({}));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ label: 'main' }) }));
const handlers = new Map<string, (event: { payload: unknown }) => unknown>();
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => unknown) => (handlers.set(name, handler), () => {}),
}));
const drops: ((event: { payload: unknown }) => void)[] = [];
vi.mock('@tauri-apps/api/webview', () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async (handler: (event: { payload: unknown }) => void) => (drops.push(handler), () => {}) }),
}));
type MenuItem = { text?: string; item?: string; enabled?: boolean; action?: () => void; items?: MenuItem[] };
const menus: MenuItem[][] = [];
vi.mock('@tauri-apps/api/menu', () => ({
  Menu: { new: async ({ items }: { items: MenuItem[] }) => (menus.push(items), { popup: async () => {} }) },
}));

const SCALE = 1.3;

function view(texts: string[]): EditorViewDto {
  return {
    title: 't',
    editable: true,
    page_count: 1,
    page_width: 595,
    page_height: 842,
    preparing: viewPreparing,
    paragraph_pages: Object.fromEntries(texts.map((_, i) => [`paragraph:${i}`, 0])),
    paragraphs: texts.map((text, i) => ({
      id: `paragraph:${i}`,
      text,
      wipo_id: null,
      number: numbers[i] ?? null,
      has_objects: text.includes('_'),
      spans: [],
    })),
    cells: Object.fromEntries(cellLines.map((line) => [line.cell, line.text])),
    revision: viewRevision,
    live_checks: liveApplies,
  } as unknown as EditorViewDto;
}

/** 문단마다 한 줄 · 한글 12pt · ASCII 6pt. */
function page(texts: string[]): PlannedPageDto {
  return {
    number: 1,
    images: pageImages,
    lines: [...texts, ...cellLines.map((line) => line.text)].map((text, i) => {
      const stops = [50];
      for (const ch of text) stops.push(stops.at(-1)! + (ch.charCodeAt(0) < 0x80 ? 6 : 12));
      return {
        top: 100 + 20 * i,
        ...(i < texts.length ? { paragraph: `paragraph:${i}` } : { paragraph: null, cell: cellLines[i - texts.length].cell }),
        start: 0,
        stops,
        glyphs: Array.from(text)
          .map((ch, k) => ({ ch, x: stops[k], size: 12, style: 0, drop: 0 }))
          .filter((glyph) => glyph.ch !== ' '),
      };
    }),
  };
}

let texts: string[] = [];
let pageImages: PlannedImageDto[] = [];
/** 문단 줄들 아래 표 칸 줄(칸마다 한 줄). */
let cellLines: { cell: string; text: string }[] = [];
let numbers: (string | null)[] = [];
let closeAnswer = true;
let marksAnswer: unknown = null;
let issuesAnswer: unknown[] = [];
let parentsAnswer: Record<string, number[]> = {};
let compareAnswer: string | null = null;
let compareHistoryAnswer: string | null = null;
let amendAnswer: unknown = null;
let batchAnswer: unknown = null;
let sourceAnswer: unknown = null;
let sourceRemembered: string | null = null;
let sourceLoadError: unknown = null;
let sourceGate: Promise<void> | null = null;
let findError: unknown = null;
let renumberAnswer: unknown[] | Record<string, unknown[]> = [];
let signAnswer: unknown[] = [];
let importNotesAnswer: unknown[] = [];
let keysAnswer: (string | null)[] = [];
let basisAnswer: unknown = null;
let submitAnswer: unknown[] = [];
let settingsAnswer: unknown = null;
/** 상시 점검: 판 번호(고칠 때마다 +1) · 가져오기가 줄 목록 · 의견서면 점검 대상 아님. */
let viewRevision = 1;
let liveIssues: unknown[] = [];
let liveApplies = true;
/** 다음 상시 점검 답을 이 약속이 풀릴 때까지 붙든다(한 번만). */
let liveGate: Promise<void> | null = null;
let sourcePinError: unknown = null;
let historyAnswer: unknown[] = [];
let historyOpened: EditorViewDto | null = null;
let settingsGate: Promise<void> | null = null;
let saveError: unknown = null;
/** 서열목록 넣기 답: 'insert' = 넣는다 · 'cancel' = 파일 고르기 취소 · 그 밖 = 그 값을 던진다. */
let sequenceAnswer: unknown = 'insert';
const calls: [string, unknown][] = [];
/** 편집 모델이 아직 안 됐다(큰 문서를 연 직후). */
let viewPreparing = false;
/** 이 명령의 답을 약속이 풀릴 때까지 붙든다 · 이 명령은 그 값을 던진다. */
const gates = new Map<string, Promise<void>>();
const failures = new Map<string, unknown>();

beforeEach(() => {
  viewPreparing = false;
  gates.clear();
  failures.clear();
  texts = ['가나다', '라마'];
  pageImages = [];
  cellLines = [];
  numbers = [];
  closeAnswer = true;
  marksAnswer = null;
  issuesAnswer = [];
  parentsAnswer = {};
  compareAnswer = null;
  compareHistoryAnswer = null;
  amendAnswer = null;
  batchAnswer = null;
  sourceAnswer = null;
  sourceRemembered = null;
  sourceLoadError = null;
  sourceGate = null;
  findError = null;
  renumberAnswer = [];
  signAnswer = [];
  importNotesAnswer = [];
  keysAnswer = [];
  basisAnswer = null;
  submitAnswer = [];
  settingsAnswer = null;
  viewRevision = 1;
  liveIssues = [];
  liveApplies = true;
  liveGate = null;
  sourcePinError = null;
  historyAnswer = [];
  historyOpened = null;
  settingsGate = null;
  saveError = null;
  sequenceAnswer = 'insert';
  calls.length = 0;
  // 쪽이 보이면 바로 그린다.
  globalThis.IntersectionObserver = class {
    constructor(private callback: IntersectionObserverCallback) {}
    observe(target: Element) {
      queueMicrotask(() => this.callback([{ isIntersecting: true, target } as IntersectionObserverEntry], this as never));
    }
    disconnect() {}
  } as never;
  Element.prototype.scrollIntoView = () => {};
  vi.mocked(invoke).mockImplementation((async (command: string, args?: Record<string, unknown>) => {
    calls.push([command, args]);
    if (gates.has(command)) await gates.get(command);
    if (failures.has(command)) throw failures.get(command);
    switch (command) {
      case 'editor_open':
      case 'editor_open_dropped':
      case 'editor_view':
        return view(texts);
      case 'editor_page':
        return page(texts);
      case 'editor_image':
        return new Uint8Array();
      case 'editor_resize_image':
      case 'editor_insert_picture':
      case 'editor_replace_picture':
        return view(texts);
      case 'editor_amendment_marks':
        return marksAnswer;
      case 'editor_claim_issues':
        return issuesAnswer;
      case 'editor_claim_parents':
        return parentsAnswer;
      case 'editor_compare_pick':
        return compareAnswer;
      case 'editor_compare_history':
        return compareHistoryAnswer;
      case 'editor_amendment_basis':
        return basisAnswer;
      case 'editor_submission_checks':
        return submitAnswer;
      case 'editor_live_checks': {
        const gate = liveGate;
        liveGate = null;
        const issues = liveIssues; // 붙들기 전에 뜬 답
        if (gate) await gate;
        return { revision: viewRevision, issues };
      }
      case 'editor_export_fin':
        return '/tmp/x.fin';
      case 'editor_export_amendment':
        return amendAnswer;
      case 'editor_export_comparison_table':
        return '/d/x_대비표.docx';
      case 'editor_fin_amendments':
        return [
          { name: 'a_1.dta', date: '2026-01-02', submitted: true },
          { name: 'a_2.dta', date: '2026-03-04', submitted: false },
        ];
      case 'editor_set_fin_amendments':
        return view(texts);
      case 'editor_batch_generate':
      case 'editor_batch_check':
        return batchAnswer;
      case 'editor_source_pick':
        if (sourceGate) await sourceGate;
        return sourceAnswer;
      case 'editor_source_load':
        if (sourceLoadError) throw sourceLoadError;
        return sourceAnswer;
      case 'editor_source_remembered':
        return sourceRemembered;
      case 'editor_source_align':
        return { ...(sourceAnswer as { alignment: object }).alignment, revision: viewRevision };
      case 'editor_source_pin':
      case 'editor_source_unpin_all':
        if (sourcePinError) throw sourcePinError;
        return (sourceAnswer as { alignment: object }).alignment;
      case 'editor_source_close':
        return undefined;
      case 'editor_paragraph_keys':
        return keysAnswer;
      case 'editor_import':
        return { view: view(texts), review: [] };
      case 'editor_import_notes':
        return importNotesAnswer;
      case 'editor_sign_table':
        return signAnswer;
      case 'editor_renumber_preview':
        return { dangling: [], skipped: [], ...(Array.isArray(renumberAnswer) ? { edits: renumberAnswer } : renumberAnswer) };
      case 'editor_replace_texts':
      case 'editor_fix_double_spaces':
        return view(texts);
      case 'editor_standardize_format':
        return { view: view(texts), changed: 2 };
      case 'editor_paste_picture':
        texts.splice(Number(String(args!.after).split(':')[1]) + 1, 0, '_');
        return view(texts);
      case 'editor_save_csv':
        return '/d/표.csv';
      case 'editor_read_review':
        return {
          proposals: [
            { label: '보정안 1', tracked: true, claims: [{ number: '1', before: ['가'], after: ['나'] }] },
            { label: '보정안 2', tracked: false, claims: [{ number: '2', before: ['다'], after: [] }] },
          ],
          notes: [
            { paragraphs: ['0001'], wrong: '가나', right: '가다', sentence: '…', positional: false },
            { paragraphs: ['0002'], wrong: '갉', right: null, sentence: '…', positional: false },
            { paragraphs: ['0003'], wrong: '라', right: '마', sentence: '…', positional: false },
            { paragraphs: ['0004'], wrong: '제1', right: '제2', sentence: '…', positional: true },
          ],
          figures: [{ number: '5', sentence: '…' }],
          matches: [3, 1, 2, 2],
        };
      case 'editor_apply_review':
        return {
          view: view(texts),
          outcome: { claims_changed: [], claims_deleted: ['2'], claims_added: [], claims_failed: [], notes_applied: [[0, 3], [1, 1]] },
        };
      case 'editor_cp949_scan':
        return Array.from(String(args!.text))
          .filter((ch) => ch === '\u2212' || ch === '\u2075')
          .map((ch) => ({
            from: ch,
            code: `U+${ch.codePointAt(0)!.toString(16).toUpperCase()}`,
            suggestion: ch === '\u2212' ? '-' : null,
            count: 1,
            context: String(args!.text),
          }));
      case 'editor_replace_text': {
        if (String(args!.text).includes('≈')) {
          throw { code: 'cp949_invalid', phase: 'generate_body', details: { char: 'U+2248' } };
        }
        const index = Number(String(args!.paragraphId).split(':')[1]);
        texts.splice(index, 1, ...String(args!.text).split('\n'));
        viewRevision += 1;
        return view(texts);
      }
      case 'editor_paste_formatted': {
        const index = Number(String(args!.paragraphId).split(':')[1]);
        const chars = Array.from(texts[index]);
        chars.splice(Number(args!.offset), 0, (args!.runs as [string, string[]][]).map(([value]) => value).join(''));
        texts.splice(index, 1, ...chars.join('').split('\n'));
        return view(texts);
      }
      case 'editor_replace_text_page_break': {
        const index = Number(String(args!.paragraphId).split(':')[1]);
        texts.splice(index, 1, ...String(args!.text).split('\n'));
        return view(texts);
      }
      case 'editor_find': {
        if (findError) throw findError;
        // 가짜 찾기: 글이 있으면 글자 그대로 · 비고 서식만이면 「굵게」 = 첫 문단 [1, 2) 하나.
        const { text, format } = args!.query as { text: string; format: string | null };
        if (!text) return format === 'bold' ? [{ paragraph_id: 'paragraph:0', start: 1, end: 2, context: '나' }] : [];
        const out: { paragraph_id: string; start: number; end: number; context: string }[] = [];
        texts.forEach((t, i) => {
          for (let at = t.indexOf(text); at >= 0; at = t.indexOf(text, at + text.length)) {
            out.push({ paragraph_id: `paragraph:${i}`, start: at, end: at + text.length, context: t });
          }
        });
        return out;
      }
      case 'editor_replace': {
        const matches = args!.matches as { paragraph_id: string; start: number; end: number }[];
        for (const m of [...matches].sort((a, b) => b.start - a.start)) {
          const i = Number(m.paragraph_id.split(':')[1]);
          const keep = args!.replacement === '' && args!.format !== 'keep';
          if (!keep) texts[i] = texts[i].slice(0, m.start) + String(args!.replacement) + texts[i].slice(m.end);
        }
        return view(texts);
      }
      case 'editor_set_alignment':
      case 'editor_shift_indent':
      case 'editor_toggle_format':
        return view(texts);
      case 'editor_new_opinion':
        texts = ['【의견내용】', ''];
        return view(texts);
      case 'editor_new_specification':
        texts = ['【발명의 설명】', '【발명의 명칭】', ''];
        return view(texts);
      case 'editor_save':
      case 'editor_save_as':
        if (saveError) throw saveError;
        return '/tmp/x.HLT';
      case 'settings_get':
        return settingsAnswer;
      case 'settings_set':
        return settingsGate ? settingsGate.then(() => args!.settings) : args!.settings;
      case 'editor_history_list':
        return historyAnswer;
      case 'editor_history_open':
        return historyOpened;
      case 'editor_open_read_only':
        return { ...view(texts), editable: false, read_only: true };
      case 'editor_close_document':
        return closeAnswer;
      case 'editor_new_tab':
        return undefined;
      case 'editor_remove_items': {
        for (const number of args!.numbers as string[]) {
          const index = texts.indexOf(`【${args!.kind} ${number}】`);
          let end = index + 1;
          if (args!.kind === '청구항') while (end < texts.length && !/^【.*】$/.test(texts[end])) end += 1;
          else if (texts[end] === '') end += 1;
          texts.splice(index, end - index);
        }
        return view(texts);
      }
      case 'editor_insert_sequence_listing': {
        if (sequenceAnswer === 'cancel') return null;
        if (sequenceAnswer !== 'insert') throw sequenceAnswer;
        const claims = texts.findIndex((text) => text.includes('【청구범위】'));
        const at = claims < 0 ? texts.length : claims;
        texts.splice(at, 0, '【서열목록】', '서열목록 전자파일 첨부(/d/seq.xml)', '');
        return { view: view(texts), body: `paragraph:${at + 1}` };
      }
      case 'editor_insert_item': {
        const index = Number(String(args!.paragraphId).split(':')[1]);
        const at = args!.before ? index : index + 1;
        const pairs = (args!.numbers as string[]).flatMap((number) => [`【${args!.kind} ${number}】`, '']);
        texts.splice(at, 0, ...pairs);
        return { view: view(texts), body: `paragraph:${at + 1}` };
      }
      case 'editor_insert_standard_heading': {
        const claims = texts.findIndex((text) => text === '【청구범위】');
        const at = claims < 0 ? texts.length : claims;
        texts.splice(at, 0, `【${args!.name}】`, '');
        return { view: view(texts), body: `paragraph:${at + 1}` };
      }
      case 'editor_keep_open':
        return undefined;
      case 'editor_close':
      case 'editor_open_pending':
        return command === 'editor_close' ? true : null;
      case 'editor_delete_range': {
        const from = Number(String(args!.fromId).split(':')[1]);
        const to = Number(String(args!.toId).split(':')[1]);
        texts.splice(from, to - from + 1, texts[from].slice(0, Number(args!.fromOffset)) + texts[to].slice(Number(args!.toOffset)));
        return view(texts);
      }
      case 'editor_toggle_format_spans':
        return view(texts);
      case 'editor_merge_paragraph': {
        const index = Number(String(args!.paragraphId).split(':')[1]);
        texts.splice(index - 1, 2, texts[index - 1] + texts[index]);
        return view(texts);
      }
    }
    throw new Error(command);
  }) as never);
});

const settle = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

async function open() {
  const root = document.createElement('div');
  document.body.replaceChildren(root);
  mountEditor(root);
  root.querySelector<HTMLButtonElement>('[data-action="open"]')!.click();
  await settle(10);
  return root;
}

function clickAt(root: HTMLElement, x: number, y: number) {
  const host = root.querySelector('.nk-page')!;
  host.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: x * SCALE, clientY: y * SCALE }));
}

function type(root: HTMLElement, text: string) {
  const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
  input.value = text;
  input.dispatchEvent(new Event('input'));
}

function press(root: HTMLElement, key: string) {
  root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
}

const q = (root: HTMLElement, selector: string) => root.querySelector<HTMLButtonElement>(selector)!;
/** 「도구」 단추 메뉴의 항목 하나를 고른다. */
async function runTool(root: HTMLElement, label: string) {
  q(root, '[data-action="tools"]').click();
  await settle(10);
  (menus.at(-1) as unknown as { text: string; action: () => void }[]).find((item) => item.text === label)!.action();
  await settle(10);
}
const last = (name: string) => calls.filter(([command]) => command === name).at(-1);
const glyphs = (root: HTMLElement) => Array.from(root.querySelectorAll('.nk-glyph')).map((glyph) => glyph.textContent).join('');

/** 원문 둘(문장 하나씩) ↔ 역문 첫 문단의 두 문장. 역문 문장 범위는 UTF-16 단위로 이미 받는다. */
const xliffSource = (extra: Record<string, unknown> = {}) => ({
  name: 'a.xlf',
  kind: 'xliff',
  pins: 0,
  pages: null,
  pages_with_text: null,
  alignment: {
    revision: 1,
    source: [
      { key: null, text: 'First.', sentences: [[0, 6]] },
      { key: null, text: 'Second.', sentences: [[0, 7]] },
    ],
    target_sentences: [['paragraph:0', [[0, 4], [5, 8]]]],
    pairs: [
      { target_id: 'paragraph:0', target_sentence: 0, source_paragraph: 0, source_sentence: 0, grade: 'sentence' },
      { target_id: 'paragraph:0', target_sentence: 1, source_paragraph: 1, source_sentence: 0, grade: 'sentence' },
    ],
    dropped_pins: [],
    pins: 0,
    number_mismatches: [],
  },
  ...extra,
});

describe('page editing', () => {
  test('typing shows at once and becomes one paragraph edit after a pause', async () => {
    const root = await open();
    clickAt(root, 63, 104); // 「나」 앞 → 자리 1
    expect(root.querySelector('.nk-caret')).not.toBeNull();
    type(root, '김');
    type(root, 'x');
    expect(glyphs(root)).toBe('가김x나다라마');
    expect(calls.filter(([command]) => command === 'editor_replace_text')).toHaveLength(0);
    await settle(500);
    expect(calls.filter(([command]) => command === 'editor_replace_text')).toEqual([
      ['editor_replace_text', { paragraphId: 'paragraph:0', text: '가김x나다' }],
    ]);
  });

  test('enter splits, backspace at the start merges, and keys typed meanwhile are kept', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    press(root, 'Enter');
    type(root, 'Z'); // 나누기가 끝나기 전에 친 글 — 새 문단 처음에 들어가야 한다.
    await settle(600);
    expect(texts).toEqual(['가', 'Z나다', '라마']);
    clickAt(root, 49, 124); // 둘째 문단 처음
    press(root, 'Backspace');
    await settle(50);
    expect(last('editor_merge_paragraph')).toEqual(['editor_merge_paragraph', { paragraphId: 'paragraph:1' }]);
    expect(texts).toEqual(['가Z나다', '라마']);
    type(root, '!');
    await settle(500);
    expect(texts).toEqual(['가!Z나다', '라마']);
  });

  /** 숨은 입력 칸에 누른 키(⌘ · ⌥ · ⇧ 와 함께). */
  const stroke = (root: HTMLElement, key: string, held: KeyboardEventInit = {}) =>
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...held }));
  const clipboardWith = (writeText: (text: string) => Promise<void>) =>
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });

  test('잘라내기: 클립보드에 쓴 뒤에만 지운다 · 못 쓰면 글을 그대로 두고 알린다 · 기다리는 동안 친 키는 뒤에 잇는다', async () => {
    const root = await open();
    clickAt(root, 63, 104); // 「나」 앞
    stroke(root, 'ArrowRight', { shiftKey: true });
    clipboardWith(async () => {
      throw new DOMException('denied', 'NotAllowedError');
    });
    stroke(root, 'x', { metaKey: true });
    await settle(10);
    expect(glyphs(root)).toBe('가나다라마');
    expect(root.querySelector('.editor-status')!.textContent).toContain('글을 지우지 않았습니다');
    // 이번엔 써진다 — 다 쓰기 전에 친 글은 지운 자리에 들어간다.
    const written: string[] = [];
    let wrote = () => {};
    clipboardWith((text) => (written.push(text), new Promise<void>((resolve) => (wrote = resolve))));
    stroke(root, 'x', { metaKey: true });
    type(root, 'Z');
    expect(glyphs(root), '아직 안 지웠다').toBe('가나다라마');
    wrote();
    await settle(10);
    expect(written).toEqual(['나']);
    expect(glyphs(root)).toBe('가Z다라마');
    await settle(500);
    expect(texts).toEqual(['가Z다', '라마']);
  });

  test('잘라내기: 클립보드가 끝내 답하지 않으면 3초 뒤 포기하고 글을 지우지 않는다', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    stroke(root, 'ArrowRight', { shiftKey: true });
    clipboardWith(() => new Promise(() => {}));
    stroke(root, 'x', { metaKey: true });
    await settle(3100);
    expect(glyphs(root)).toBe('가나다라마');
    type(root, 'Q'); // 고른 글을 덮어 친다 — 키가 다시 살아 있다.
    expect(glyphs(root)).toBe('가Q다라마');
    await settle(500);
  });

  test('⇧→ 는 문단 끝을 넘어 다음 문단까지 고른다', async () => {
    const root = await open();
    clickAt(root, 85, 104); // 「다」 뒤
    stroke(root, 'ArrowRight', { shiftKey: true });
    stroke(root, 'ArrowRight', { shiftKey: true });
    stroke(root, 'Backspace');
    await settle(10);
    expect(last('editor_delete_range')![1]).toEqual({ fromId: 'paragraph:0', fromOffset: 3, toId: 'paragraph:1', toOffset: 1 });
    expect(texts).toEqual(['가나다마']);
  });

  test('맥: ⌥← 낱말 · ⌥⌫ 낱말 지우기 · ⌘→ 줄 끝 · ⌘↓ 문서 끝', async () => {
    texts = ['제1 몸체(10)는 돈다', '끝 문단'];
    const root = await open();
    clickAt(root, 49, 104);
    stroke(root, 'ArrowRight', { metaKey: true }); // 줄 끝
    stroke(root, 'ArrowLeft', { altKey: true }); // 「돈다」 앞
    type(root, '잘 ');
    expect(glyphs(root)).toBe('제1몸체(10)는잘돈다끝문단');
    stroke(root, 'Backspace', { altKey: true }); // 방금 친 「잘 」
    expect(glyphs(root)).toBe('제1몸체(10)는돈다끝문단');
    stroke(root, 'ArrowDown', { metaKey: true });
    type(root, '!');
    expect(glyphs(root)).toBe('제1몸체(10)는돈다끝문단!');
    await settle(500);
    expect(texts).toEqual(['제1 몸체(10)는 돈다', '끝 문단!']);
  });

  test('⌘F 는 Caps Lock 이 켜져 있어도 찾기 막대를 연다', async () => {
    const root = await open();
    const event = new KeyboardEvent('keydown', { key: 'F', metaKey: true, bubbles: true, cancelable: true });
    document.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(root.querySelector<HTMLElement>('.find-bar')!.hidden).toBe(false);
    expect(document.activeElement).toBe(root.querySelector('.find-text'));
  });

  test('같은 탭에 다른 문서를 열면 앞 문서의 커서가 남지 않는다(친 글이 엉뚱한 문단에 들어가지 않게)', async () => {
    const root = await open();
    clickAt(root, 63, 124);
    expect(root.querySelector('.nk-caret')).not.toBeNull();
    texts = ['새 문서', '둘째'];
    q(root, '[data-action="open"]').click();
    await settle(10);
    expect(root.querySelector('.nk-caret')).toBeNull();
    type(root, 'X');
    await settle(500);
    expect(texts).toEqual(['새 문서', '둘째']);
  });

  test('paste keeps Word/Seoan formatting via HTML; plain clipboard keeps the old path', async () => {
    const root = await open();
    const paste = (data: Record<string, string>) => {
      const event = new Event('paste', { bubbles: true, cancelable: true });
      Object.defineProperty(event, 'clipboardData', { value: { getData: (type: string) => data[type] ?? '' } });
      root.querySelector('.caret-input')!.dispatchEvent(event);
    };
    clickAt(root, 63, 104); // 「나」 앞(1)
    paste({ 'text/plain': 'H2O\nx', 'text/html': '<p>H<sub>2</sub>O</p><p>x</p>' });
    await settle(50);
    expect(last('editor_paste_formatted')).toEqual([
      'editor_paste_formatted',
      { paragraphId: 'paragraph:0', offset: 1, runs: [['H', []], ['2', ['subscript']], ['O\nx', []]] },
    ]);
    expect(texts).toEqual(['가H2O', 'x나다', '라마']);
    type(root, '!'); // 커서는 붙인 글 끝(둘째 조각 「x」 뒤)
    await settle(500);
    expect(texts).toEqual(['가H2O', 'x!나다', '라마']);
    const before = calls.filter(([command]) => command === 'editor_paste_formatted').length;
    paste({ 'text/plain': '글만', 'text/html': '<p>글만</p>' });
    await settle(500);
    expect(calls.filter(([command]) => command === 'editor_paste_formatted')).toHaveLength(before);
    expect(texts).toEqual(['가H2O', 'x!글만나다', '라마']);
  });

  test('그림 붙이기: 글 없이 그림만 든 ⌘V → 흑백 · 우클릭 「그림 붙이기(색 그대로)」 → 원본 색 · 점검 창 「표준서식으로 모두 고치기」', async () => {
    texts = ['가나다', '라마'];
    const root = await open();
    clickAt(root, 63, 104);
    const png = new File([new Uint8Array([137, 80, 78, 71])], 'a.png', { type: 'image/png' });
    const event = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'clipboardData', { value: { getData: () => '', files: [png] } });
    root.querySelector('.caret-input')!.dispatchEvent(event);
    await settle(50);
    expect(last('editor_paste_picture')).toEqual([
      'editor_paste_picture',
      { after: 'paragraph:0', offset: null, pngBase64: btoa(String.fromCharCode(137, 80, 78, 71)), monochrome: true },
    ]);
    Object.defineProperty(navigator, 'clipboard', {
      value: { read: async () => [{ types: ['image/png'], getType: async () => new Blob([new Uint8Array([1, 2])], { type: 'image/png' }) }] },
      configurable: true,
    });
    clickAt(root, 63, 104);
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 63 * SCALE, clientY: 104 * SCALE }),
    );
    await settle(10);
    await menus.at(-1)!.find((item) => item.text === '그림 붙이기(색 그대로)')!.action!();
    await settle(30);
    expect(last('editor_paste_picture')![1]).toEqual(expect.objectContaining({ monochrome: false, pngBase64: btoa(String.fromCharCode(1, 2)) }));
    // 제출 전 점검의 「표준서식」 묶음 → 모두 고치기.
    submitAnswer = [{ kind: 'format', paragraph_id: 'paragraph:0', detail: '「가나다」 — 글자 크기 16pt' }];
    root.querySelector<HTMLButtonElement>('[data-action="fin"]')!.click();
    await settle(30);
    const box = root.querySelector<HTMLFormElement>('.submit-ask')!;
    box.querySelector<HTMLButtonElement>('.submit-fix-format')!.click();
    await settle(30);
    expect(last('editor_standardize_format')).toEqual(['editor_standardize_format', undefined]);
    expect(box.textContent).toContain('2문단을 표준서식');
    q(box, '.item-cancel').click();
    await settle(10);
  });

  test('cmd/ctrl+enter breaks the page at the caret; tab types a tab instead of leaving the page', async () => {
    const root = await open();
    clickAt(root, 63, 104); // 「나」 앞(1)
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }));
    await settle(50);
    expect(last('editor_replace_text_page_break')).toEqual([
      'editor_replace_text_page_break',
      { paragraphId: 'paragraph:0', text: '가\n나다' },
    ]);
    expect(calls.filter(([command]) => command === 'editor_replace_text')).toHaveLength(0);
    expect(texts).toEqual(['가', '나다', '라마']);
    // 커서는 새 쪽 첫머리(둘째 조각 처음) — 치면 거기 들어간다.
    const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    root.querySelector('.caret-input')!.dispatchEvent(tab);
    expect(tab.defaultPrevented, '포커스를 옮기지 않는다').toBe(true);
    await settle(500);
    expect(texts).toEqual(['가', '\t나다', '라마']);
  });

  describe('find and replace', () => {
    const bar = (root: HTMLElement) => root.querySelector<HTMLElement>('.find-bar')!;
    const findText = (root: HTMLElement) => root.querySelector<HTMLInputElement>('.find-text')!;
    const enter = (element: HTMLElement) => element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const click = (root: HTMLElement, action: string) => root.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)!.click();
    const label = (root: HTMLElement) => root.querySelector('.find-count')!.textContent;
    const count = (name: string) => calls.filter(([command]) => command === name).length;

    test('format-only find selects the match on the page and keeps focus in the find box', async () => {
      const root = await open();
      click(root, 'find');
      root.querySelector<HTMLSelectElement>('.find-format')!.value = 'bold';
      click(root, 'find-next');
      await settle(30);
      expect(last('editor_find')).toEqual(['editor_find', { query: { text: '', format: 'bold', case_insensitive: false, whole_word: false, regex: false } }]);
      expect(root.querySelectorAll('.nk-sel').length, '쪽 위에 고른 표시').toBeGreaterThan(0);
      expect(bar(root).hidden).toBe(false);
      expect(document.activeElement, '포커스는 찾기 칸에').toBe(findText(root));
    });

    test('no match names what was searched', async () => {
      const root = await open();
      click(root, 'find');
      root.querySelector<HTMLSelectElement>('.find-format')!.value = 'italic';
      click(root, 'find-next');
      await settle(30);
      expect(label(root)).toContain('기울임 글자: 찾는 것이 없습니다');
    });

    test('enter walks the results without editing the paragraph', async () => {
      texts = ['가나가나', '가'];
      const root = await open();
      click(root, 'find');
      findText(root).value = '가';
      findText(root).focus();
      enter(findText(root));
      await settle(30);
      expect(label(root)).toMatch(/^1 \/ 3/);
      // 사람처럼 지금 포커스가 있는 곳에 Enter — 포커스가 찾기 칸을 떠나면 다음 찾기가 안 된다.
      const focused = () => document.activeElement as HTMLElement;
      enter(focused());
      await settle(30);
      expect(label(root)).toMatch(/^2 \/ 3/);
      enter(focused());
      await settle(30);
      enter(focused());
      await settle(30);
      expect(label(root), '끝에서 처음으로').toMatch(/^1 \/ 3/);
      expect(count('editor_replace_text')).toBe(0);
      expect(texts).toEqual(['가나가나', '가']);
    });

    test('replace shows first, then replaces only what is shown, and moves on', async () => {
      texts = ['가나가나', '가'];
      const root = await open();
      click(root, 'find');
      findText(root).value = '가';
      root.querySelector<HTMLInputElement>('.replace-text')!.value = '다';
      click(root, 'replace-one');
      await settle(30);
      expect(count('editor_replace'), '첫 클릭은 보여 주기만').toBe(0);
      click(root, 'replace-one');
      await settle(30);
      expect(last('editor_replace')![1]).toMatchObject({ matches: [{ paragraph_id: 'paragraph:0', start: 0, end: 1 }], replacement: '다' });
      expect(texts).toEqual(['다나가나', '가']);
      expect(label(root), '다음 결과로').toMatch(/^1 \/ 2/);
      click(root, 'replace-one');
      await settle(30);
      expect(texts).toEqual(['다나다나', '가']);
    });

    test('an edit after finding makes replace find again instead of using stale offsets', async () => {
      texts = ['가나가나', '라'];
      const root = await open();
      click(root, 'find');
      findText(root).value = '가';
      click(root, 'find-next');
      await settle(30);
      // 다른 곳을 고친다(다시 굽기 → 새 판).
      clickAt(root, 49, 124);
      type(root, 'Z');
      await settle(500);
      const replaced = count('editor_replace');
      click(root, 'replace-one');
      await settle(30);
      expect(count('editor_replace'), '낡은 결과로 바꾸지 않는다').toBe(replaced);
      expect(count('editor_find')).toBe(2);
    });

    test('replace all with an empty text and a format keeps the text', async () => {
      texts = ['가나가나'];
      const root = await open();
      click(root, 'find');
      findText(root).value = '가';
      root.querySelector<HTMLSelectElement>('.replace-format')!.value = 'bold';
      click(root, 'replace-all');
      await settle(30);
      expect(last('editor_replace')![1]).toMatchObject({ replacement: '', format: 'bold' });
      expect(texts).toEqual(['가나가나']);
      expect(label(root)).toBe('2곳 바꿈');
    });
  });

  test('새 명세서: 종류 · 선택사항 창(실용신안 → 도면 고정 · PCT → 유예 끔) → 명령 인자', async () => {
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="new-spec"]')!.click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.spec-ask')!;
    const kind = box.querySelector<HTMLSelectElement>('.spec-kind')!;
    const check = (name: string) => box.querySelector<HTMLInputElement>(`.spec-${name}`)!;
    expect(check('drawings').checked).toBe(true);
    check('deferred').checked = true;
    kind.value = 'utility';
    kind.dispatchEvent(new Event('change'));
    expect([check('drawings').disabled, check('drawings').checked, check('deferred').disabled, check('deferred').checked]).toEqual([true, true, false, true]);
    kind.value = 'pct';
    kind.dispatchEvent(new Event('change'));
    expect([check('drawings').disabled, check('deferred').disabled, check('industrial').disabled]).toEqual([false, true, false]);
    check('drawings').checked = false;
    check('industrial').checked = true;
    box.requestSubmit();
    await settle(30);
    expect(last('editor_new_specification')).toEqual([
      'editor_new_specification',
      { kind: 'pct', options: { drawings: false, deferred: false, industrial: true } },
    ]);
    expect(texts[1]).toBe('【발명의 명칭】');
  });

  test('new opinion opens a blank opinion with its one identification item', async () => {
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="new-opinion"]')!.click();
    await settle(30);
    expect(last('editor_new_opinion')).toEqual(['editor_new_opinion', undefined]);
    expect(glyphs(root)).toBe('【의견내용】');
  });

  test('removed tools are gone: paragraph window, numbering, font size', async () => {
    const root = await open();
    for (const gone of ['[data-action="panel"]', '[data-action="number"]', '.font-size']) {
      expect(root.querySelector(gone), gone).toBeNull();
    }
    expect(root.querySelectorAll('.tb-group svg.tb-icon').length).toBeGreaterThan(10);
  });

  test('cmd+s saves over the opened file, shift+cmd+s saves as', async () => {
    await open();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 's', metaKey: true, bubbles: true }));
    await settle(20);
    expect(last('editor_save')).toBeDefined();
    expect(last('editor_save_as')).toBeUndefined();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'S', metaKey: true, shiftKey: true, bubbles: true }));
    await settle(20);
    expect(last('editor_save_as')).toBeDefined();
  });

  test('빈 책상(시작 화면): 문서가 없을 때만 보이고 · 「열기」는 툴바 열기와 같다 · 닫으면 다시 · 저장하면 낙관', async () => {
    const root = document.createElement('div');
    document.body.replaceChildren(root);
    mountEditor(root);
    const desk = root.querySelector<HTMLElement>('.desk-empty')!;
    expect(desk.hidden).toBe(false);
    expect(root.querySelector('.editor-pages')!.contains(desk), '쪽 칸을 비워도 지워지지 않게 바깥에').toBe(false);
    desk.querySelector<HTMLButtonElement>('[data-start="open"]')!.click();
    await settle(10);
    expect(last('editor_open')).toBeDefined();
    expect(desk.hidden).toBe(true);
    root.querySelector<HTMLButtonElement>('[data-action="save"]')!.click();
    await settle(20);
    expect(root.querySelector('.seal')!.classList.contains('stamped')).toBe(true);
    closeAnswer = true;
    root.querySelector<HTMLButtonElement>('[data-action="close-document"]')!.click();
    await settle(20);
    expect(desk.hidden).toBe(false);
  });

  test('close document clears the page; cancelling keeps it', async () => {
    const root = await open();
    closeAnswer = false;
    root.querySelector<HTMLButtonElement>('[data-action="close-document"]')!.click();
    await settle(20);
    expect(root.querySelectorAll('.nk-page').length, '취소하면 그대로').toBeGreaterThan(0);
    closeAnswer = true;
    root.querySelector<HTMLButtonElement>('[data-action="close-document"]')!.click();
    await settle(20);
    expect(root.querySelectorAll('.nk-page')).toHaveLength(0);
    expect(root.querySelector<HTMLButtonElement>('[data-action="save"]')!.disabled, '저장은 다시 잠긴다').toBe(true);
    expect(root.querySelector<HTMLButtonElement>('[data-action="open"]')!.disabled).toBe(false);
  });

  test('alignment buttons set the caret paragraph', async () => {
    const root = await open();
    clickAt(root, 63, 124); // 둘째 문단
    root.querySelector<HTMLButtonElement>('[data-action="align-center"]')!.click();
    await settle(20);
    expect(last('editor_set_alignment')).toEqual(['editor_set_alignment', { paragraphIds: ['paragraph:1'], align: 'center' }]);
  });

  test('a lost mouseup does not keep dragging the caret (the view would jump back to it)', async () => {
    const root = await open();
    clickAt(root, 49, 104);
    // 뗌을 놓쳤다: 단추를 누르지 않은 채 움직인다.
    const host = root.querySelector('.nk-page')!;
    host.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, buttons: 0, clientX: 80 * SCALE, clientY: 104 * SCALE }));
    expect(root.querySelectorAll('.nk-sel')).toHaveLength(0);
  });

  test('a selection spans paragraphs: painted per line, formatted at once, deleted in one edit', async () => {
    const root = await open();
    clickAt(root, 63, 104); // 첫 문단 「나」 앞(1)
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0, shiftKey: true, clientX: 63 * SCALE, clientY: 124 * SCALE }),
    ); // 둘째 문단 「마」 앞(1)
    expect(root.querySelectorAll('.nk-sel')).toHaveLength(2);
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'b', metaKey: true, bubbles: true }));
    await settle(20);
    expect(last('editor_toggle_format_spans')).toEqual([
      'editor_toggle_format_spans',
      { spans: [['paragraph:0', 1, 3], ['paragraph:1', 0, 1]], format: 'bold' },
    ]);
    type(root, 'Q'); // 덮어 치기 = 지우기 한 번 + 그 자리에 친 글
    await settle(600);
    expect(calls.filter(([command]) => command === 'editor_delete_range')).toEqual([
      ['editor_delete_range', { fromId: 'paragraph:0', fromOffset: 1, toId: 'paragraph:1', toOffset: 1 }],
    ]);
    expect(texts).toEqual(['가Q마']);
  });

  test('right-click opens an editing menu: moves the caret outside the selection, keeps it inside', async () => {
    const root = await open();
    const host = root.querySelector('.nk-page')!;
    const rightClick = (x: number, y: number) =>
      host.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x * SCALE, clientY: y * SCALE }));
    rightClick(63, 124); // 고른 것 없이 둘째 문단
    await settle(10);
    const first = menus.at(-1)!;
    const entry = (items: MenuItem[], text: string) => items.find((item) => item.text === text)!;
    expect(entry(first, '복사').enabled).toBe(false);
    expect(first.some((item) => item.item === 'Paste')).toBe(true);
    // 첫 문단 1..3 을 고르고 그 안을 우클릭 → 고른 것이 남고 굵게가 고른 곳에 걸린다.
    clickAt(root, 63, 104);
    host.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, shiftKey: true, clientX: 87 * SCALE, clientY: 104 * SCALE }));
    rightClick(70, 104);
    await settle(10);
    const second = menus.at(-1)!;
    expect(entry(second, '복사').enabled).toBe(true);
    entry(second, '굵게').action!();
    await settle(20);
    expect(last('editor_toggle_format')).toEqual([
      'editor_toggle_format',
      { paragraphId: 'paragraph:0', start: 1, end: 3, format: 'bold' },
    ]);
    // ⌘T = 새 탭.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 't', metaKey: true, bubbles: true }));
    await settle(10);
    expect(last('editor_new_tab')).toBeDefined();
  });

  test('closing sends typed text first, then asks the backend (which prompts to save)', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    type(root, '김');
    await handlers.get('close-requested')!({ payload: 'other-tab' }); // 다른 탭 몫은 무시
    expect(last('editor_close')).toBeUndefined();
    await handlers.get('close-requested')!({ payload: 'main' });
    const order = calls.map(([command]) => command).filter((command) => command === 'editor_replace_text' || command === 'editor_close');
    expect(order).toEqual(['editor_replace_text', 'editor_close']);
  });

  test('a character the backend rejects is taken back off the page and explained', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    type(root, '≈');
    await settle(10); // CP949 밖일 수 있는 글자는 바탕에 한 번 물어본 뒤 넣는다
    expect(glyphs(root)).toBe('가≈나다라마');
    await settle(600);
    expect(glyphs(root)).toBe('가나다라마');
    expect(root.querySelector('.editor-error')!.textContent).toContain('「≈」(U+2248)는 통특기 문자 집합');
    type(root, '김'); // 다음 고침은 다시 된다(거절된 글자를 다시 보내지 않는다)
    await settle(600);
    expect(texts[0]).toBe('가김나다');
  });

  test('typing or pasting a character outside CP949 asks in a review table first', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    type(root, 'a\u2212b');
    await settle(10);
    const box = document.querySelector<HTMLFormElement>('.cp949-review')!;
    expect(box).not.toBeNull();
    expect(box.querySelector('.cp949-char')!.textContent).toBe('\u2212');
    expect(box.querySelector<HTMLInputElement>('[data-row="0"]')!.value).toBe('-');
    type(root, '김'); // 표가 떠 있는 동안 친 글은 기다렸다가 뒤에 들어간다
    box.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await settle(10);
    expect(document.querySelector('.cp949-review')).toBeNull();
    expect(glyphs(root)).toBe('가a-b김나다라마');

    // 대응 없는 글자(⁵): 칸이 비면 못 닫는다 · 취소하면 넣지 않는다.
    type(root, 'x\u2075');
    await settle(10);
    const second = document.querySelector<HTMLFormElement>('.cp949-review')!;
    second.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await settle(10);
    expect(second.querySelector('.cp949-error')!.textContent).toContain('U+2075');
    second.querySelector<HTMLButtonElement>('.cp949-cancel')!.click();
    await settle(10);
    expect(document.querySelector('.cp949-review')).toBeNull();
    expect(glyphs(root)).toBe('가a-b김나다라마');
    // 친 글의 반영(지연 저장)까지 끝낸다 — 남겨 두면 뒤 테스트 도중에 나가 그 테스트의 문서를 바꾼다(가짜 문서는 공유).
    await settle(500);
  });

  test('a picture is picked by clicking it and resized by dragging its corner, ratio locked', async () => {
    pageImages = [{ object_code: 3, image: 'image:0', x: 50, top: 200, width: 100, height: 50 }];
    URL.createObjectURL = () => 'blob:x';
    const root = await open();
    const picture = root.querySelector<HTMLImageElement>('img.nk-image')!;
    expect(picture.dataset.image).toBe('image:0');
    picture.getBoundingClientRect = () => ({ left: 65, top: 260, right: 195, bottom: 325 }) as DOMRect;
    picture.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 100, clientY: 300 }));
    const handle = root.querySelector<HTMLElement>('.nk-image-handle')!;
    expect(handle).not.toBeNull();
    // 오른쪽으로 40px · 아래로 조금 → 가로를 따르고 세로는 비율대로.
    handle.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 195, clientY: 325 }));
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 235, clientY: 330 }));
    const width = 100 * SCALE + 40;
    expect(picture.style.width).toBe(`${width}px`);
    expect(parseFloat(picture.style.height)).toBeCloseTo(width / 2);
    window.dispatchEvent(new MouseEvent('mouseup'));
    await settle(10);
    const args = last('editor_resize_image')![1] as { image: string; scale: number };
    expect(args.image).toBe('image:0');
    expect(args.scale).toBeCloseTo(width / (100 * SCALE));
    // 그림 밖을 누르면 고르기가 풀린다.
    clickAt(root, 63, 104);
    expect(root.querySelector('.nk-image-frame')).toBeNull();
  });

  test('picture into a table cell: the menu works in a cell and inserts at the caret offset there', async () => {
    cellLines = [{ cell: 'cell:0:0:1', text: '가나' }];
    const root = await open();
    clickAt(root, 63, 144); // 칸 줄 「가|나」
    await settle(10);
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 63 * SCALE, clientY: 144 * SCALE }),
    );
    await settle(10);
    const item = menus.at(-1)!.find((entry) => entry.text === '이미지 파일 선택하기')!;
    expect(item.enabled).toBe(true);
    item.action!();
    await settle(10);
    expect(last('editor_insert_picture')).toEqual(['editor_insert_picture', { after: 'cell:0:0:1', offset: 1 }]);
    // 문단에서는 칸 자리 없이 문단 뒤로.
    clickAt(root, 63, 104);
    await settle(10);
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 63 * SCALE, clientY: 104 * SCALE }),
    );
    await settle(10);
    menus.at(-1)!.find((entry) => entry.text === '이미지 파일 선택하기')!.action!();
    await settle(10);
    expect(last('editor_insert_picture')).toEqual(['editor_insert_picture', { after: 'paragraph:0', offset: null }]);
  });

  test('picture size by numbers: right-click a picture → mm fields, ratio locked → resize by that scale', async () => {
    // 그린 크기 71.24 × 35.24pt → 표시 72 × 36pt = 25.4 × 12.7mm.
    pageImages = [{ object_code: 3, image: 'image:0', x: 50, top: 200, width: 71.24, height: 35.24 }];
    URL.createObjectURL = () => 'blob:x';
    const root = await open();
    const menu = async (x: number, y: number) => {
      // 다시 그리면 그림 요소가 새로 생긴다.
      const picture = root.querySelector<HTMLImageElement>('img.nk-image')!;
      picture.getBoundingClientRect = () => ({ left: 65, top: 260, right: 195, bottom: 325 }) as DOMRect;
      root.querySelector('.nk-page')!.dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x, clientY: y }),
      );
      await settle(10);
      return menus.at(-1)!.find((item) => item.text === '그림 크기…')!;
    };
    expect((await menu(30, 30)).enabled).toBe(false); // 그림 밖
    (await menu(100, 300)).action!();
    const across = root.querySelector<HTMLInputElement>('.picture-width')!;
    const down = root.querySelector<HTMLInputElement>('.picture-height')!;
    expect([across.value, down.value]).toEqual(['25.4', '12.7']);
    across.value = '50.8';
    across.dispatchEvent(new Event('input'));
    expect(down.value).toBe('25.4');
    down.value = '6.35';
    down.dispatchEvent(new Event('input'));
    expect(across.value).toBe('12.7');
    root.querySelector<HTMLFormElement>('.item-ask')!.requestSubmit();
    await settle(10);
    const args = last('editor_resize_image')![1] as { image: string; scale: number };
    expect(args.image).toBe('image:0');
    expect(args.scale).toBeCloseTo(0.5);
    expect(root.querySelector('.item-ask')).toBeNull();
    // 취소는 부르지 않는다.
    const count = calls.filter(([command]) => command === 'editor_resize_image').length;
    (await menu(100, 300)).action!();
    root.querySelector<HTMLButtonElement>('.item-cancel')!.click();
    await settle(10);
    expect(calls.filter(([command]) => command === 'editor_resize_image').length).toBe(count);
  });

  test('replace picture: right-click a picture → 그림 바꾸기… replaces that image (off a picture it is disabled)', async () => {
    pageImages = [{ object_code: 3, image: 'image:0', x: 50, top: 200, width: 71.24, height: 35.24 }];
    URL.createObjectURL = () => 'blob:x';
    const root = await open();
    const menu = async (x: number, y: number) => {
      const picture = root.querySelector<HTMLImageElement>('img.nk-image')!;
      picture.getBoundingClientRect = () => ({ left: 65, top: 260, right: 195, bottom: 325 }) as DOMRect;
      root.querySelector('.nk-page')!.dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x, clientY: y }),
      );
      await settle(10);
      return menus.at(-1)!.find((item) => item.text === '그림 바꾸기…')!;
    };
    expect((await menu(30, 30)).enabled).toBe(false);
    (await menu(100, 300)).action!();
    await settle(10);
    expect(last('editor_replace_picture')).toEqual(['editor_replace_picture', { image: 'image:0' }]);
  });

  test('review report: 보정안 → pick a proposal and the typo fixes (right word editable) → applied in one edit', async () => {
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="review"]')!.click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.review-ask')!;
    expect(box.querySelectorAll('input[name="proposal"]').length).toBe(3); // 두 안 + 걸지 않음
    expect(box.textContent).toContain('바뀐 항 1');
    expect(box.textContent).toContain('추적 변경 없음');
    expect(box.textContent).toContain('도 5');
    // 바른 말이 없는 후보 · 한 자리만 고치라는 후보는 꺼져 있다 · 걸릴 곳 수를 보여 준다.
    const checks = [...box.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    expect(checks.map((c) => c.checked)).toEqual([true, false, true, false]);
    expect(box.textContent).toContain('(3곳)');
    expect(box.textContent).toContain('한 자리만');
    box.querySelector<HTMLInputElement>('input[name="proposal"][value="1"]')!.checked = true;
    checks[2].checked = false;
    box.querySelector<HTMLInputElement>('.review-right[data-note="1"]')!.value = '…';
    checks[1].checked = true;
    box.requestSubmit();
    await settle(30);
    expect(last('editor_apply_review')).toEqual([
      'editor_apply_review',
      {
        claims: [{ number: '2', before: ['다'], after: [] }],
        tracked: false,
        notes: [
          { paragraphs: ['0001'], wrong: '가나', right: '가다', sentence: '…', positional: false },
          { paragraphs: ['0002'], wrong: '갉', right: '…', sentence: '…', positional: false },
        ],
      },
    ]);
    expect(root.querySelector('.review-ask')).toBeNull();
    expect(root.querySelector('.editor-status')!.textContent).toContain('삭제 2 · 오기 4곳 정정 · 도면 1개');
    await settle(500);
  });

  test('review report: 「N곳」 folds the window and walks the places inside those numbered paragraphs (find bar) · leftovers after applying', async () => {
    texts = ['제1 가', '제1 나 제1', '제1 다', '끝'];
    numbers = [null, '0004', '0003', null];
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="review"]')!.click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.review-ask')!;
    // 찾기 막대에 고른 범위가 있어도 「N곳」은 그 번호 문단 전체에서(고른 범위를 「전체」로).
    const range = root.querySelector<HTMLSelectElement>('.find-range')!;
    range.value = 'claims';
    range.dispatchEvent(new Event('change'));
    // 한 자리만 고치라는 정정(꺼짐) 「2곳」 → 창을 접고 찾기 막대로 · 범위 밖 같은 말은 세지 않는다.
    box.querySelector<HTMLButtonElement>('.review-goto[data-note="3"]')!.click();
    await settle(10);
    expect(box.hidden).toBe(true);
    const bar = root.querySelector<HTMLElement>('.find-bar')!;
    expect(bar.hidden).toBe(false);
    expect(root.querySelector<HTMLInputElement>('.find-text')!.value).toBe('제1');
    expect(root.querySelector<HTMLElement>('.find-scope')!.textContent).toContain('범위 【0004】');
    const label = root.querySelector('.find-count')!;
    expect(label.textContent).toMatch(/^1 \/ 2/);
    root.querySelector<HTMLButtonElement>('[data-action="find-next"]')!.click();
    await settle(10);
    expect(label.textContent).toMatch(/^2 \/ 2/);
    // 모두 바꾸기도 범위 안만.
    root.querySelector<HTMLInputElement>('.replace-text')!.value = '제1';
    root.querySelector<HTMLButtonElement>('[data-action="replace-all"]')!.click();
    await settle(10);
    const replaced = last('editor_replace')![1] as { matches: { paragraph_id: string }[] };
    expect(replaced.matches.map((m) => m.paragraph_id)).toEqual(['paragraph:1', 'paragraph:1']);
    // 띠 → 창이 다시 보인다(고른 것 그대로) · 걸면 띠도 사라진다.
    root.querySelector<HTMLButtonElement>('.review-reopen')!.click();
    expect(box.hidden).toBe(false);
    expect(root.querySelector('.review-reopen')).toBeNull();
    box.querySelector<HTMLButtonElement>('.review-goto[data-note="3"]')!.click();
    await settle(10);
    box.requestSubmit();
    await settle(30);
    expect(root.querySelector('.review-reopen')).toBeNull();
    // 걸지 않은 정정 가운데 그 자리에 남은 것(【0004】의 「제1」 2곳 · 【0002】는 문서에 없다).
    expect(root.querySelector<HTMLElement>('.find-scope')!.hidden).toBe(true);
    const left = root.querySelector<HTMLButtonElement>('.review-left')!;
    expect(left.hidden).toBe(false);
    expect(left.textContent).toBe('남은 오기 2곳');
    bar.hidden = true;
    left.click();
    await settle(10);
    expect(bar.hidden).toBe(false);
    expect(root.querySelector<HTMLElement>('.find-scope')!.textContent).toContain('【0004】');
    expect(label.textContent).toMatch(/ \/ 2/);
    // 찾을 글을 새로 치면 범위가 풀려 문서 전체에서.
    const field = root.querySelector<HTMLInputElement>('.find-text')!;
    field.value = '제1';
    field.dispatchEvent(new Event('input'));
    root.querySelector<HTMLButtonElement>('[data-action="find-next"]')!.click();
    await settle(10);
    expect(root.querySelector<HTMLElement>('.find-scope')!.hidden).toBe(true);
    expect(label.textContent).toMatch(/ \/ 4/);
    await settle(500);
  });

  test('⌘G 가기: 식별번호 → caret at that paragraph start (typing goes there) · unknown keeps the box with a hint', async () => {
    texts = ['【기술분야】', '가나다', '라마'];
    numbers = [null, '0001', '0002'];
    const root = await open();
    const go = () => document.dispatchEvent(new KeyboardEvent('keydown', { key: 'g', metaKey: true, bubbles: true }));
    go();
    let box = root.querySelector<HTMLFormElement>('.go-ask')!;
    const field = box.querySelector<HTMLInputElement>('.go-text')!;
    field.value = '9';
    box.requestSubmit();
    expect(root.querySelector('.go-ask')).not.toBeNull();
    expect(box.querySelector('.item-hint')!.textContent).toContain('「9」이(가) 없습니다');
    field.value = '【0002】';
    box.requestSubmit();
    expect(root.querySelector('.go-ask')).toBeNull();
    await settle();
    expect(root.querySelector('.editor-status')!.textContent).toBe('가기: 【0002】');
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:2', text: 'X라마' })]);
    go();
    box = root.querySelector<HTMLFormElement>('.go-ask')!;
    box.querySelector('.go-text')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(root.querySelector('.go-ask')).toBeNull();
  });

  test('개요: 마디를 누르면 그 문단에 커서 · 커서가 보이면 커서의 절, 안 보이면 화면 맨 위 문단의 절이 강조된다', async () => {
    texts = ['【발명의 설명】', '가나', '【청구범위】', '【청구항 1】', '가나', '【청구항 2】', '라마'];
    const root = await open();
    const label = (name: string) =>
      [...root.querySelectorAll<HTMLButtonElement>('.tree-label')].find((each) => each.textContent === name)!;
    label('청구항 2').click();
    type(root, 'X');
    await settle(500);
    // 표제를 누르면 표제 뒤 첫 본문 문단 처음(표제 글 앞에 들어가지 않는다).
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:6', text: 'X라마' })]);
    // 화면 맨 위 = 넷째 줄(【청구항 1】 · 줄 top = 100 + 20 × 3).
    const pagesRoot = root.querySelector<HTMLElement>('.editor-pages')!;
    pagesRoot.getBoundingClientRect = () => ({ top: 0, bottom: 800 }) as DOMRect;
    root.querySelector<HTMLElement>('.nk-page')!.getBoundingClientRect = () => ({ top: -160 * 1.3, bottom: 900 }) as DOMRect;
    pagesRoot.dispatchEvent(new Event('scroll'));
    await settle(50);
    // 커서(【청구항 2】 아래 문단)가 화면에 보인다 — 맨 위 문단의 절(청구항 1)이 아니라 눌러 간 절.
    expect([...root.querySelectorAll('.tree-label.current')].map((each) => each.textContent)).toEqual(['청구항 2']);
    // 커서가 화면 아래로 벗어나면 맨 위 문단이 든 절.
    pagesRoot.getBoundingClientRect = () => ({ top: 0, bottom: 50 }) as DOMRect;
    pagesRoot.dispatchEvent(new Event('scroll'));
    await settle(50);
    expect([...root.querySelectorAll('.tree-label.current')].map((each) => each.textContent)).toEqual(['청구항 1']);
  });

  test('청구항 나무: 종속항은 첫 인용 항 아래 · 다중 인용 · 종속 수 · 누르면 그 항으로', async () => {
    texts = ['【청구범위】', '【청구항 1】', '가', '【청구항 2】', '나', '【청구항 3】', '다', '【청구항 4】', '라', '【청구항 5】', '마'];
    parentsAnswer = { '1': [], '2': [1], '3': [1, 2], '4': [], '5': [3] };
    const root = await open();
    await settle(50);
    const row = (name: string) =>
      [...root.querySelectorAll<HTMLLIElement>('.tree li')].find((li) => li.querySelector(':scope > .tree-row .tree-label')!.firstChild?.nextSibling?.textContent === name)!;
    const kids = (name: string) =>
      [...row(name).querySelectorAll(':scope > ul > li > .tree-row .tree-label')].map((label) => label.textContent);
    expect(kids('청구범위')).toEqual(['청구항 1종속 3', '청구항 4']);
    expect(kids('청구항 1')).toEqual(['청구항 2', '청구항 3제1·2항 · 종속 1']);
    expect(kids('청구항 2')).toEqual([]);
    expect(kids('청구항 3')).toEqual(['청구항 5']);
    row('청구항 3').querySelector<HTMLButtonElement>('.tree-label')!.click();
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:6', text: 'X다' })]);
  });

  test('자동 저장: 판이 바뀐 뒤 2분 손을 멈추면 한 번 · 그 사이 고치면 다시 센다', async () => {
    const root = await open();
    vi.useFakeTimers();
    try {
      const saves = () => calls.filter(([c]) => c === 'editor_autosave').length;
      clickAt(root, 63, 104);
      type(root, 'X');
      await vi.advanceTimersByTimeAsync(500); // 친 글을 보내 판이 바뀐다
      vi.advanceTimersByTime(60_000);
      type(root, 'Y');
      await vi.advanceTimersByTimeAsync(500); // 다시 고침 → 처음부터 센다
      vi.advanceTimersByTime(AUTOSAVE_MS - 60_000);
      expect(saves()).toBe(0);
      vi.advanceTimersByTime(60_000);
      expect(saves()).toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });

  test('일괄: 메뉴 → 폴더 HLT 만들기(진행 · 결과 표 · 요약) · 폴더 점검(종류별 열 · CSV)', async () => {
    const root = await open();
    q(root, '[data-action="batch"]').click();
    await settle(10);
    const items = menus[menus.length - 1] as unknown as { text: string; action: () => void }[];
    expect(items.map((item) => item.text)).toEqual(['폴더 HLT 만들기…', '폴더 제출 전 점검…']);
    batchAnswer = [
      { file: 'a.docx', status: '만듦', detail: 'a.HLT' },
      { file: 'b.xml', status: '있음', detail: 'b.HLT' },
      { file: 'c.xml', status: '실패', detail: 'structure_invalid' },
    ];
    items[0].action();
    handlers.get('batch-progress')!({ payload: { at: 1, total: 3, file: 'b.xml' } });
    expect(root.querySelector('.batch-progress')!.textContent).toContain('일괄 2/3 · b.xml');
    await settle(10);
    expect(root.querySelector<HTMLElement>('.batch-progress')!.hidden).toBe(true);
    expect(root.querySelector('.editor-status')!.textContent).toBe('폴더 HLT 만들기 — 만듦 1 · 있음 1 · 실패 1');
    expect([...root.querySelectorAll('.batch-body tbody tr')].map((tr) => tr.textContent)).toEqual([
      'a.docx만듦a.HLT',
      'b.xml있음b.HLT',
      'c.xml실패structure_invalid',
    ]);
    q(root, '.batch-close').click();
    expect(root.querySelector('.batch-shade')).toBeNull();

    batchAnswer = [
      { file: 'a.HLT', counts: { sign_shared: 2, citation: 1 }, error: null },
      { file: 'z.fin', counts: {}, error: 'io_error' },
    ];
    items[1].action();
    await settle(10);
    const head = [...root.querySelectorAll('.batch-body th')].map((th) => th.textContent);
    expect(head[0]).toBe('파일');
    expect(head.slice(-2)).toEqual(['합계', '열지 못함']);
    // 칸은 점검 종류마다 하나 · 차례대로 — 종류가 늘어도 수가 제 머리 아래에 있어야 한다.
    const counts: Record<string, number> = { sign_shared: 2, citation: 1 };
    const row = ['a.HLT', ...SUBMIT_GROUPS.map(([kind]) => String(counts[kind] ?? 0)), '3', ''];
    expect(head.slice(1, -2)).toEqual(SUBMIT_GROUPS.map(([, name]) => name.replace(/\(.*\)$/, '')));
    const first = [...root.querySelectorAll('.batch-body tbody tr')][0];
    expect([...first.querySelectorAll('td')].map((td) => td.textContent)).toEqual(row);
    expect(root.querySelector('.editor-status')!.textContent).toBe('폴더 제출 전 점검 — 2개 파일 · 걸린 파일 1');
    q(root, '.batch-csv').click();
    await settle(10);
    const [, args] = last('editor_save_csv')!;
    expect((args as { name: string }).name).toBe('제출 전 점검.csv');
    expect((args as { text: string }).text.split('\r\n')[1]).toBe(row.map((cell) => `"${cell}"`).join(','));
  });

  test('toCsv: 따옴표 · 쉼표 · 줄바꿈이 든 칸', () => {
    expect(toCsv([['a,b', '그는 "예"'], ['줄\n바꿈', '']])).toBe('"a,b","그는 ""예"""\r\n"줄\n바꿈",""');
  });

  const sourcePane = (root: HTMLElement) => root.querySelector<HTMLElement>('.editor-source')!;
  const sourceSpan = (root: HTMLElement, p: number) => sourcePane(root).querySelector<HTMLElement>(`p[data-p="${p}"] [data-s]`)!;

  test('원문 나란히(XLIFF): 머리 글 · 커서를 둘째 문장에 두면 원문 둘째 세그먼트가 .current 이고 역문 문장이 칠해진다 · 다시 누르면 닫기', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    const pane = sourcePane(root);
    expect(pane.hidden).toBe(false);
    expect(pane.querySelector('.source-title')!.textContent).toBe('a.xlf · 문장 짝 2 · 문단만 0 · 손 고정 0');
    expect(last('editor_source_pick')).toBeDefined();
    expect(sourceSpan(root, 0).classList.contains('current')).toBe(false);
    clickAt(root, 105, 104); // 첫 문단 둘째 문장
    expect(sourceSpan(root, 1).classList.contains('current')).toBe(true);
    expect(sourceSpan(root, 0).classList.contains('current')).toBe(false);
    expect(root.querySelectorAll('.nk-src.sentence')).toHaveLength(1);
    expect(root.querySelector<HTMLElement>('.nk-src')!.style.pointerEvents).toBe(''); // 닿음은 CSS(pointer-events: none)
    clickAt(root, 60, 104); // 첫 문장
    expect(sourceSpan(root, 0).classList.contains('current')).toBe(true);
    clickAt(root, 60, 124); // 짝 없는 문단 → 칠하지 않는다
    expect(pane.querySelectorAll('.current, .current-para')).toHaveLength(0);
    expect(root.querySelectorAll('.nk-src')).toHaveLength(0);
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(pane.hidden).toBe(true);
    expect(root.querySelectorAll('.nk-src')).toHaveLength(0);
  });

  test('원문 문장을 누르면 역문 짝 문장 처음에 커서가 놓인다(고침이 그 자리로 간다)', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    sourceSpan(root, 1).click();
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')![1]).toEqual(expect.objectContaining({ paragraphId: 'paragraph:0', text: '가나다. X라마.' }));
  });

  test('손 고정: ⌥-누르기는 지금 커서 문장과 그 원문 문장으로 고정한다 · 커서가 없으면 안내', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    sourceSpan(root, 0).dispatchEvent(new MouseEvent('click', { bubbles: true, altKey: true }));
    expect(root.querySelector('.editor-status')!.textContent).toBe('먼저 역문 문장에 커서를 두세요.');
    expect(last('editor_source_pin')).toBeUndefined();
    clickAt(root, 105, 104);
    sourceAnswer = withAlignment({ pins: 1 }); // Rust 가 센 수가 머리에 실린다
    sourceSpan(root, 0).dispatchEvent(new MouseEvent('click', { bubbles: true, altKey: true }));
    await settle(10);
    expect(last('editor_source_pin')).toEqual([
      'editor_source_pin',
      { pin: { target_id: 'paragraph:0', target_sentence: 1, source_paragraph: 0, source_sentence: 0 } },
    ]);
    expect(sourcePane(root).querySelector('.source-title')!.textContent).toContain('손 고정 1');
  });

  test('「손 고정 지우기」는 한 번 더 눌러야 지운다 · 글을 못 읽은 PDF 는 알린다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource({ kind: 'pdf', name: 'a.pdf', pins: 2, pages: 10, pages_with_text: 2 });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    const pane = sourcePane(root);
    expect(pane.querySelector('.source-warn')!.textContent).toBe('10쪽 중 2쪽에서만 글을 읽었습니다');
    const unpin = [...pane.querySelectorAll<HTMLButtonElement>('.source-head button')].find((b) => b.textContent === '손 고정 지우기')!;
    unpin.click();
    await settle(10);
    expect(last('editor_source_unpin_all')).toBeUndefined();
    unpin.click();
    await settle(10);
    expect(calls.filter(([command]) => command === 'editor_source_unpin_all')).toHaveLength(1);
    expect(pane.querySelector('.source-title')!.textContent).toContain('손 고정 0');
  });

  test('문서를 닫았다 열고 원문 나란히를 누르면 고르기 창 없이 기억된 원문을 연다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    sourceRemembered = '/d/a.xlf';
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(last('editor_source_load')).toEqual(['editor_source_load', { path: '/d/a.xlf' }]);
    expect(last('editor_source_pick')).toBeUndefined();
    q(root, '[data-action="close-document"]').click();
    await settle(20);
    expect(sourcePane(root).hidden).toBe(true);
  });

  test('판이 바뀌면 다시 정렬을 받아 원문 창을 고친다(낡은 판 결과는 버리고 다시 받는다)', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    clickAt(root, 60, 104);
    calls.length = 0;
    type(root, 'X');
    await settle(1800);
    expect(calls.filter(([command]) => command === 'editor_source_align').length).toBeGreaterThan(0);
    expect(sourcePane(root).querySelectorAll('p[data-p]')).toHaveLength(2);
  });

  const withAlignment = (extra: Record<string, unknown>) => {
    const base = xliffSource();
    return { ...base, alignment: { ...base.alignment, ...extra } };
  };
  const pinButton = (root: HTMLElement) => [...root.querySelectorAll<HTMLButtonElement>('.source-head button')].find((b) => /^(손 고정 지우기|한 번 더)/.test(b.textContent!))!;
  const dropOne = { target_id: 'paragraph:1', target_sentence: 0, source_paragraph: 1, source_sentence: 0 };

  test('머리의 손 고정 수는 Rust 가 준 pins 에서 적용 안 된 것을 뺀다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = withAlignment({ pins: 3, dropped_pins: [dropOne] });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(sourcePane(root).querySelector('.source-title')!.textContent).toBe('a.xlf · 문장 짝 2 · 문단만 0 · 손 고정 2(적용 안 됨 1)');
  });

  test('머리는 수가 다른 짝이 있을 때만 그 수를 보인다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    const one = { target_id: 'paragraph:0', target_sentence: 1, source_paragraph: 1, source_sentence: 0, only_in_target: ['40'], only_in_source: ['44'] };
    sourceAnswer = withAlignment({ number_mismatches: [one] });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(sourcePane(root).querySelector('.source-title')!.textContent).toBe('a.xlf · 문장 짝 2 · 문단만 0 · 손 고정 0 · 수 다름 1');
    expect(sourcePane(root).querySelectorAll('.source-body .number-mismatch').length).toBe(1);
  });

  test('손 고정 지우기: 머리를 다시 그리면 확인이 처음으로 돌아간다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = withAlignment({ pins: 2 });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    pinButton(root).click();
    expect(pinButton(root).textContent).toBe('한 번 더 누르면 지웁니다');
    clickAt(root, 60, 104);
    type(root, 'X');
    await settle(1800); // 고침 → 다시 정렬 → 머리를 다시 그린다
    expect(pinButton(root).textContent).toBe('손 고정 지우기');
    pinButton(root).click();
    await settle(10);
    expect(last('editor_source_unpin_all')).toBeUndefined();
    expect(pinButton(root).textContent).toBe('한 번 더 누르면 지웁니다');
  });

  test('손 고정 지우기: 4초가 지나면 확인이 풀린다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = withAlignment({ pins: 2 });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    vi.useFakeTimers();
    try {
      pinButton(root).click();
      expect(pinButton(root).textContent).toBe('한 번 더 누르면 지웁니다');
      vi.advanceTimersByTime(4001);
      expect(pinButton(root).textContent).toBe('손 고정 지우기');
    } finally {
      vi.useRealTimers();
    }
  });

  test('원문 창을 사용자가 닫으면 Rust 에 알린다 · 읽는 중에 문서를 닫으면 늦은 결과는 버리고 안내를 걷는다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(last('editor_source_close')).toBeDefined();
    let release!: () => void;
    sourceGate = new Promise<void>((resolve) => (release = resolve));
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toBe('원문을 읽는 중입니다…');
    q(root, '[data-action="close-document"]').click();
    await settle(20);
    release();
    await settle(20);
    expect(sourcePane(root).hidden).toBe(true);
    expect(root.querySelector('.editor-status')!.textContent).not.toBe('원문을 읽는 중입니다…');
  });

  test('고치는 즉시 칠한 것을 거둔다(옛 범위가 새 글 위에 앉지 않게) · 정렬이 오면 되살아난다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    clickAt(root, 105, 104);
    expect(root.querySelectorAll('.nk-src')).toHaveLength(1);
    type(root, 'X');
    expect(root.querySelectorAll('.nk-src')).toHaveLength(0);
    expect(sourcePane(root).querySelectorAll('.current')).toHaveLength(0);
    await settle(1800);
    expect(sourcePane(root).querySelectorAll('.current')).toHaveLength(1);
  });

  test('커서가 없을 때 쪽을 스크롤하면 맨 위 문단의 짝 원문 문단이 칸 맨 위로 온다(칠하지 않는다)', async () => {
    texts = ['가나다. 라마.', '바사.'];
    const base = xliffSource().alignment;
    sourceAnswer = withAlignment({ pairs: [...base.pairs, { target_id: 'paragraph:1', target_sentence: null, source_paragraph: 1, source_sentence: null, grade: 'paragraph' }] });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    const body = root.querySelector<HTMLElement>('.source-body')!;
    const offsetTop = vi.spyOn(HTMLElement.prototype, 'offsetTop', 'get').mockImplementation(function (this: HTMLElement) {
      return this.dataset.p === '1' ? 300 : 0;
    });
    const pagesRoot = root.querySelector<HTMLElement>('.editor-pages')!;
    pagesRoot.getBoundingClientRect = () => ({ top: 0, bottom: 800 }) as DOMRect;
    root.querySelector<HTMLElement>('.nk-page')!.getBoundingClientRect = () => ({ top: -120 * 1.3, bottom: 900 }) as DOMRect;
    pagesRoot.dispatchEvent(new Event('scroll'));
    await settle(50);
    expect(body.scrollTop).toBe(300);
    expect(body.querySelectorAll('.current, .current-para')).toHaveLength(0);
    offsetTop.mockRestore();
  });

  test('R-4b: 쪽이 그려진 뒤에도 커서가 안 보이면 맨 위 문단의 원문 자리로 한 번 더 따라간다', async () => {
    settingsAnswer = { autosave_minutes: 5, history_keep: 10, history_days: 30, zoom: 1, marks_default: false, pinned_on: false, pinned_height: 220, snippets: [] }; // 배율 저장이 되어야 쪽이 다시 그려진다
    texts = ['가나다. 라마.', '바사.'];
    const base = xliffSource().alignment;
    sourceAnswer = withAlignment({ pairs: [...base.pairs, { target_id: 'paragraph:1', target_sentence: null, source_paragraph: 1, source_sentence: null, grade: 'paragraph' }] });
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    const body = root.querySelector<HTMLElement>('.source-body')!;
    const offsetTop = vi.spyOn(HTMLElement.prototype, 'offsetTop', 'get').mockImplementation(function (this: HTMLElement) {
      return this.dataset.p === '1' ? 300 : 0;
    });
    const pagesRoot = root.querySelector<HTMLElement>('.editor-pages')!;
    pagesRoot.getBoundingClientRect = () => ({ top: 0, bottom: 800 }) as DOMRect;
    const rect = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      return (this.classList.contains('nk-page') ? { top: -120 * 1.3, bottom: 900 } : { top: 0, bottom: 800 }) as DOMRect; // 새로 만든 쪽 상자에도 걸리게 원형에
    });
    expect(body.scrollTop).toBe(0);
    q(root, '[data-action="zoom-in"]').click(); // 쪽을 다시 그린다(스크롤 이벤트 없이)
    await settle(50);
    expect(body.scrollTop).toBe(300);
    rect.mockRestore();
    offsetTop.mockRestore();
  });

  test('R-3: 배율 상자는 가운데 칸 안에 있다(점검 띠와 같은 부모)', async () => {
    const root = await open();
    const zoom = root.querySelector('.zoom-box')!;
    expect(zoom.parentElement).toBe(root.querySelector('.editor-center'));
    expect(zoom.parentElement).toBe(strip(root).parentElement);
    await settle(500);
  });

  test('원문 열기가 실패하면 까닭을 알린다 · 읽는 중에는 안내를 보인다', async () => {
    sourceLoadError = { code: 'verification_failed', phase: 'source' };
    sourceRemembered = '/d/a.xlf';
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('원문 열기 실패');
    expect(sourcePane(root).hidden).toBe(true);
  });

  test('찾기 옵션: Aa · 단어 · .* 토글이 찾기 조건에 실리고 · 정규식 모두 바꾸기는 조건을 넘긴다 · 잘못된 정규식은 까닭', async () => {
    texts = ['제1항 제2항'];
    const root = await open();
    q(root, '[data-action="find"]').click();
    const field = root.querySelector<HTMLInputElement>('.find-text')!;
    field.value = '제1항';
    q(root, '.find-option[data-option="case_insensitive"]').click();
    q(root, '.find-option[data-option="regex"]').click();
    q(root, '[data-action="find-next"]').click();
    await settle(10);
    expect(last('editor_find')![1]).toEqual({
      query: { text: '제1항', format: null, case_insensitive: true, whole_word: false, regex: true },
    });
    root.querySelector<HTMLInputElement>('.replace-text')!.value = '청구항 $1';
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    expect((last('editor_replace')![1] as { pattern: unknown }).pattern).toEqual({
      text: '제1항', format: null, case_insensitive: true, whole_word: false, regex: true,
    });
    // 정규식을 끄면 넘기지 않는다.
    q(root, '.find-option[data-option="regex"]').click();
    field.value = '제2항';
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    expect((last('editor_replace')![1] as { pattern: unknown }).pattern).toBeNull();
    findError = { code: 'structure_invalid', details: { reason: 'find_pattern', message: 'unclosed group' } };
    field.value = '(';
    q(root, '[data-action="find-next"]').click();
    await settle(10);
    expect(root.querySelector('.find-count')!.textContent).toBe('찾을 글 오류: unclosed group');
  });

  test('툴바 단추를 눌러도 포커스가 문서에 남아 되돌리기 · 글쇠가 이어진다 · 조합 중이면 글자를 맺고 돌아온다', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    const input = q(root, '.caret-input') as unknown as HTMLTextAreaElement;
    const button = q(root, '[data-action="align-center"]');
    const press = () => {
      const down = new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true });
      // 브라우저가 하는 일: 막지 않은 mousedown 은 포커스를 단추로 옮긴다.
      if (button.querySelector('svg')!.dispatchEvent(down)) button.focus();
      button.click();
    };
    expect(document.activeElement).toBe(input);
    press();
    expect(document.activeElement, '한글 조합을 깨는 포커스 왕복도 없다').toBe(input);
    await settle(10);
    input.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    let left = 0;
    input.addEventListener('blur', () => left++);
    press();
    expect(left, '조합 중에는 포커스가 떠나 글자가 맺힌다').toBeGreaterThan(0);
    expect(document.activeElement).toBe(input);
    input.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }));
  });

  test('도구 → 청구항 번호 다시 매기기: 미리 보기(바뀐 곳만) · 적용은 한 번에 · 이미 차례면 알림 · 최종본이면 경고', async () => {
    const long = '부재를 포함하고, 상기 부재는 기판 위에 놓이는 것을 특징으로 하는, 제3항에 있어서 그 밖의 부재를 더 포함하는 장치.';
    texts = ['【청구항 1】', '장치.', '【청구항 3】', long];
    const root = await open();
    const tool = (label: string) => runTool(root, label);
    renumberAnswer = [];
    await tool('청구항 번호 다시 매기기…');
    expect(root.querySelector('.editor-status')!.textContent).toBe('청구항 번호가 이미 차례대로입니다.');
    renumberAnswer = [
      { id: 'paragraph:2', before: '【청구항 3】', after: '【청구항 2】' },
      { id: 'paragraph:3', before: long, after: long.replace('제3항', '제2항') },
    ];
    await tool('청구항 번호 다시 매기기…');
    const shade = root.querySelector('.renumber-shade')!;
    expect(shade.querySelector('strong')!.textContent).toBe('청구항 번호 다시 매기기 — 2곳');
    expect([...shade.querySelectorAll('tbody td')].map((td) => td.textContent)).toEqual([
      '【청구항 3】',
      '【청구항 2】',
      '…으로 하는, 제3항에 있어서 그…',
      '…으로 하는, 제2항에 있어서 그…',
    ]);
    expect(shade.querySelector('.renumber-warn')).toBeNull();
    q(root, '.renumber-apply').click();
    await settle(10);
    expect((last('editor_replace_texts')![1] as { edits: string[][] }).edits[0]).toEqual(['paragraph:2', '【청구항 2】']);
    expect(root.querySelector('.renumber-shade')).toBeNull();
  });

  test('번호 다시 매기기: 지운 항의 인용과 고치지 않은 번호를 보이고 · 그 자리로 간다', async () => {
    texts = ['【청구항 1】', '장치.', '【청구항 3】', '제2항에 있어서, 제1항의 돌기와 4개의 볼트.'];
    const root = await open();
    renumberAnswer = {
      edits: [{ id: 'paragraph:2', before: '【청구항 3】', after: '【청구항 2】' }],
      dangling: [{ id: 'paragraph:3', number: 2, context: '제2항에 있어서', collides: true }],
      skipped: [{ id: 'paragraph:1', number: 4, context: '돌기와 4개의 <볼트>', collides: false }],
    };
    await runTool(root, '청구항 번호 다시 매기기…');
    const left = [...root.querySelectorAll('.renumber-left')];
    expect(left.map((box) => box.querySelector('strong')!.textContent)).toEqual([
      '문서에 없는 청구항을 가리키는 인용 1곳 — 고치지 않으니 먼저 확인하세요',
      '개수 · 치수로 보아 고치지 않은 번호 1곳 — 인용이면 손으로 고치세요',
    ]);
    expect(left[0].querySelector('em')!.textContent).toBe('매긴 뒤 다른 청구항을 가리킴');
    expect(left[1].querySelector('span')!.textContent).toBe('돌기와 4개의 <볼트>');
    expect(left[1].querySelector('em')).toBeNull();
    expect(q(root, '.renumber-apply').textContent, '인용이 딴 항을 가리키게 되면 단추 이름으로도 알린다').toBe('그래도 적용');
    left[1].querySelector<HTMLButtonElement>('.table-go')!.click();
    await settle(10);
    expect(root.querySelector('.renumber-shade')).toBeNull();
    expect(last('editor_replace_texts'), '가기는 아무것도 고치지 않는다').toBeUndefined();
    type(root, '새');
    await settle(500);
    expect((last('editor_replace_text')![1] as { paragraphId: string }).paragraphId).toBe('paragraph:1');
  });

  test('번호 다시 매기기: 최종본(식별번호가 있는 문서)이면 보정 실무 경고', async () => {
    texts = ['【청구항 1】', '장치.', '【청구항 3】', '제1항에 있어서.'];
    numbers = ['0001', null, null, null];
    const root = await open();
    renumberAnswer = [{ id: 'paragraph:2', before: '【청구항 3】', after: '【청구항 2】' }];
    q(root, '[data-action="tools"]').click();
    await settle(10);
    (menus[menus.length - 1] as unknown as { text: string; action: () => void }[])[0].action();
    await settle(10);
    expect(root.querySelector('.renumber-warn')!.textContent).toContain('보정에서는 지운 청구항의 번호를 다시 매기지 않고');
  });

  test('도구 → 부호 목록: 표(부호 · 이름(수) · 부호의 설명 · 수) · 가기는 처음 나온 문단으로', async () => {
    texts = ['가나다', '몸체(10)', '덮개'];
    const root = await open();
    signAnswer = [
      { sign: '10', names: [['몸체', 2], ['본체', 1]], listed: '몸체', count: 3, first: 'paragraph:1' },
      { sign: '30', names: [], listed: '남은 부재', count: 0, first: 'paragraph:2' },
    ];
    q(root, '[data-action="tools"]').click();
    await settle(10);
    (menus[menus.length - 1] as unknown as { text: string; action: () => void }[]).find((item) => item.text === '부호 목록')!.action();
    await settle(10);
    const shade = root.querySelector('.sign-shade')!;
    expect(shade.querySelector('strong')!.textContent).toBe('부호 목록 — 2개');
    const first = [...shade.querySelectorAll('tbody tr')][0];
    expect([...first.querySelectorAll('td')].slice(0, 4).map((td) => td.textContent)).toEqual(['10', '몸체(2) · 본체(1)', '몸체', '3']);
    q(shade as HTMLElement, '.table-go').click();
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:1' })]);
    expect(root.querySelector('.sign-shade')).toBeNull();
  });

  test('식별번호 미리 보기: 번호 없는 문서는 매겨질 번호를 흐리게 · ⌘G 도 그 번호로 · 번호 있는 문서는 제 번호', async () => {
    texts = ['【기술분야】', '가나다', '라마'];
    keysAnswer = [null, 'p:0001', 'p:0002'];
    const root = await open();
    await settle(20);
    expect([...root.querySelectorAll('.nk-pnum.planned')].map((mark) => mark.textContent)).toEqual(['[0001]', '[0002]']);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'g', metaKey: true, bubbles: true }));
    const box = root.querySelector<HTMLFormElement>('.go-ask')!;
    box.querySelector<HTMLInputElement>('.go-text')!.value = '2';
    box.requestSubmit();
    expect(root.querySelector('.go-ask')).toBeNull();
    await settle();
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:2' })]);
  });

  test('식별번호 미리 보기: 제 번호가 있는 문서(최종본)에는 미리 본 번호를 쓰지 않는다', async () => {
    texts = ['【기술분야】', '가나다', '라마'];
    numbers = [null, '0007', null];
    keysAnswer = [null, 'p:0007', 'p:0002'];
    const root = await open();
    await settle(20);
    expect(root.querySelectorAll('.nk-pnum.planned').length).toBe(0);
    expect([...root.querySelectorAll('.nk-pnum')].map((mark) => mark.textContent)).toEqual(['[0007]']);
  });

  test('고친 곳 이동: ⌘] 다음 · ⌘[ 앞 · 끝에서 돌아간다 · 연 뒤 고친 것으로 묻는다', async () => {
    texts = ['가', '나', '다', '라'];
    const root = await open();
    const key = (k: string) => document.dispatchEvent(new KeyboardEvent('keydown', { key: k, metaKey: true, bubbles: true }));
    const status = () => root.querySelector('.editor-status')!.textContent;
    marksAnswer = { paragraphs: [], changed: [], added: [], removed: [] };
    key(']');
    await settle(10);
    expect(status()).toBe('연 뒤 고친 곳이 없습니다.');
    marksAnswer = {
      paragraphs: [
        { id: 'paragraph:2', inserted: [[0, 1]], deleted: [] },
        { id: 'paragraph:0', inserted: [[0, 1]], deleted: [] },
        { id: 'paragraph:2', inserted: [[0, 1]], deleted: [] },
      ],
      changed: [],
      added: [],
      removed: [],
    };
    key(']');
    await settle(10);
    expect(status()).toBe('고친 곳 1/2');
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: false, file: false }]);
    key(']');
    await settle(10);
    expect(status()).toBe('고친 곳 2/2');
    key(']');
    await settle(10);
    expect(status()).toBe('고친 곳 1/2 (처음으로 돌아왔습니다)');
    key('[');
    await settle(10);
    expect(status()).toBe('고친 곳 2/2 (끝으로 갔습니다)');
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:2' })]);
  });

  test('들여쓰기 · 들여쓰기 취소: 커서 문단을 한 단(800)씩 더 · 덜 (툴바 단추 · 우클릭과 같은 길)', async () => {
    const root = await open();
    clickAt(root, 63, 104);
    q(root, '[data-action="outdent"]').click();
    await settle(10);
    expect(last('editor_shift_indent')).toEqual(['editor_shift_indent', { paragraphIds: ['paragraph:0'], step: -800 }]);
    q(root, '[data-action="indent"]').click();
    await settle(10);
    expect(last('editor_shift_indent')).toEqual(['editor_shift_indent', { paragraphIds: ['paragraph:0'], step: 800 }]);
    // ⇧Tab 도 들여쓰기 취소다 — 탭 문자를 넣지 않는다.
    calls.length = 0;
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true }));
    await settle(10);
    expect(last('editor_shift_indent')).toEqual(['editor_shift_indent', { paragraphIds: ['paragraph:0'], step: -800 }]);
    await settle(500);
    expect(glyphs(root)).not.toContain('\t');
    expect(calls.some(([c]) => c === 'editor_replace_text'), '탭 문자를 넣지 않는다').toBe(false);
  });

  const SETTINGS = {
    autosave_minutes: 5,
    history_keep: 10,
    history_days: 30,
    zoom: 1.2,
    marks_default: false,
    pinned_on: false,
    pinned_height: 220,
    snippets: [{ name: '첫머리', text: '의견' }],
  };
  const keyDown = (key: string) => document.dispatchEvent(new KeyboardEvent('keydown', { key, metaKey: true, bubbles: true }));

  test('설정: 배율 · 문단부호 기본 · 자동 저장 간격을 시작할 때 걸고 · ⌘+ ⌘− ⌘0 은 배율을 저장 · 다른 탭이 바꾸면 따른다', async () => {
    settingsAnswer = SETTINGS;
    const root = await open();
    await settle(10);
    const pageWidth = () => Math.round(parseFloat(root.querySelector<HTMLElement>('.nk-page')!.style.width) * 10) / 10;
    // 배율은 문서 쪽만(툴바 · 창 전체는 그대로) — 쪽 상자 폭이 배율만큼.
    expect(pageWidth()).toBe(Math.round(595 * SCALE * 1.2 * 10) / 10);
    expect(calls.some(([c]) => c === 'editor_set_zoom'), '창 전체 확대는 쓰지 않는다').toBe(false);
    expect(q(root, '[data-action="marks"]').getAttribute('aria-pressed')).toBe('false');
    vi.useFakeTimers();
    try {
      const saves = () => calls.filter(([c]) => c === 'editor_autosave').length;
      clickAt(root, 63, 104);
      type(root, 'X');
      await vi.advanceTimersByTimeAsync(500);
      vi.advanceTimersByTime(AUTOSAVE_MS);
      expect(saves(), '기본 2분이 아니라 설정의 5분').toBe(0);
      vi.advanceTimersByTime(5 * 60_000 - AUTOSAVE_MS);
      expect(saves()).toBe(1);
    } finally {
      vi.useRealTimers();
    }
    // 앞 테스트들이 띄운 편집기도 document 키를 듣는다 — 키는 「이 값이 저장됐다」만, 걸음은 이 편집기 단추로 잰다.
    const zooms = () => calls.filter(([c]) => c === 'settings_set').map(([, a]) => (a as { settings: { zoom: number } }).settings.zoom);
    keyDown('=');
    await settle(10);
    expect(zooms()).toContain(1.3);
    expect(pageWidth()).toBe(Math.round(595 * SCALE * 1.3 * 10) / 10);
    calls.length = 0;
    q(root, '[data-action="zoom-out"]').click();
    q(root, '[data-action="zoom-out"]').click();
    await settle(10);
    expect(zooms(), '연달아 눌러도 한 걸음씩').toEqual([1.2, 1.1]);
    q(root, '[data-action="zoom-reset"]').click();
    await settle(10);
    expect(zooms().at(-1)).toBe(1);
    expect(pageWidth()).toBe(Math.round(595 * SCALE * 10) / 10);
    expect(q(root, '.zoom-level').textContent).toBe('100%');
    // 다른 탭이 문단부호 기본을 켰다.
    handlers.get('settings-changed')!({ payload: { ...SETTINGS, marks_default: true } });
    expect(q(root, '[data-action="marks"]').getAttribute('aria-pressed')).toBe('true');
    await settle(500);
  });

  const issueOf = (severity: string, paragraph_id: string | null) => ({ severity, code: 'K-1', paragraph_id, detail: '이유' });
  const strip = (root: HTMLElement) => root.querySelector<HTMLButtonElement>('.live-strip')!;
  const checks = () => calls.filter(([c]) => c === 'editor_live_checks').length;

  test('상시 점검: 오류가 있는 문서를 열면 띠에 건수(여백 표시는 없다) · 고쳐서 없애면 1초 뒤 0', async () => {
    liveIssues = [issueOf('error', 'paragraph:0'), issueOf('warning', 'paragraph:1'), issueOf('warning', null)];
    const root = await open();
    await settle(10);
    expect(strip(root).hidden).toBe(false);
    expect(strip(root).textContent).toBe('점검 오류 1 · 경고 2');
    expect(root.querySelectorAll('.nk-live').length, '여백 동그라미는 그리지 않는다').toBe(0);
    // 띠를 누르면 점검 창만 — 커서가 놓이지 않고 · 제출파일은 만들지 않는다(「그래도 만들기」 없음).
    submitAnswer = [{ kind: 'spacing', paragraph_id: 'paragraph:0', detail: '공백' }];
    strip(root).click();
    await settle(10);
    expect(root.querySelector('.nk-caret'), '커서가 놓이지 않았다').toBeNull();
    expect(root.querySelector('.submit-ask button[type="submit"]')).toBeNull();
    expect(root.querySelector('.submit-ask .item-cancel')!.textContent).toBe('닫기');
    expect(calls.some(([c]) => c === 'editor_export_fin')).toBe(false);
    root.querySelector<HTMLElement>('.submit-ask .item-cancel')!.click();
    // 고쳐서 점검이 비면 1초 뒤 「점검 통과」.
    liveIssues = [];
    clickAt(root, 63, 104);
    type(root, 'X');
    await settle(500);
    expect(strip(root).textContent, '1초가 지나기 전엔 그대로').toBe('점검 오류 1 · 경고 2');
    await settle(1100);
    expect(strip(root).textContent).toBe('점검 통과');
    expect(root.querySelectorAll('.nk-live').length).toBe(0);
    await settle(500);
  });

  test('점검 창: 【대표도】 없음만 걸려도 빈 창이 아니라 그 까닭이 보인다', async () => {
    liveIssues = [issueOf('warning', null)];
    const root = await open();
    await settle(10);
    submitAnswer = [{ kind: 'representative_missing', paragraph_id: null, detail: '도면이 있는데 【대표도】가 없습니다' }];
    strip(root).click();
    await settle(10);
    expect(root.querySelector('.submit-ask strong')!.textContent).toBe('제출 전 점검 — 1건');
    expect([...root.querySelectorAll('.submit-ask li')].map((row) => row.textContent)).toEqual(['도면이 있는데 【대표도】가 없습니다']);
  });

  test('상시 점검: 도구 메뉴에서 끄면 표시 · 띠가 사라지고 fetch 가 안 불린다 · 켜면 돌아온다', async () => {
    liveIssues = [issueOf('error', 'paragraph:0')];
    settingsAnswer = { ...SETTINGS, zoom: 1, live_checks: true };
    const root = await open();
    await settle(10);
    expect(strip(root).hidden).toBe(false);
    q(root, '[data-action="tools"]').click();
    await settle(10);
    const item = menus.at(-1)!.find((entry) => entry.text?.endsWith('상시 점검 표시'))!;
    expect(item.text).toBe('✓ 상시 점검 표시');
    item.action!();
    await settle(10);
    expect((last('settings_set')![1] as { settings: { live_checks: boolean } }).settings.live_checks).toBe(false);
    expect(strip(root).hidden).toBe(true);
    expect(root.querySelectorAll('.nk-live').length).toBe(0);
    const before = checks();
    clickAt(root, 63, 104);
    type(root, 'Y');
    await settle(1300);
    expect(checks(), '끈 동안은 가져오지 않는다').toBe(before);
    item.action!();
    await settle(10);
    expect(strip(root).textContent).toBe('점검 오류 1 · 경고 0');
    expect(checks()).toBeGreaterThan(before);
    await settle(500);
  });

  test('상시 점검: 의견서는 띠 자체가 안 보이고 fetch 도 안 한다', async () => {
    liveApplies = false;
    liveIssues = [issueOf('error', 'paragraph:0')];
    const root = await open();
    await settle(1200);
    expect(strip(root).hidden).toBe(true);
    expect(root.querySelectorAll('.nk-live').length).toBe(0);
    expect(checks()).toBe(0);
  });

  test('고정 창: 켜면 청구범위에서 시작 · 아래에서 고치면 고정 창 글이 바뀐다 · 닫으면 비고 다른 문서는 그 청구범위', async () => {
    texts = ['【발명의 설명】', '가나다', '【청구범위】', '【청구항 1】', '장치.'];
    settingsAnswer = { ...SETTINGS, zoom: 1 };
    const root = await open();
    await settle(10);
    const pane = root.querySelector<HTMLElement>('.editor-pinned')!;
    expect(pane.hidden).toBe(true);
    q(root, '[data-action="pinned"]').click();
    await settle(10);
    expect(pane.hidden).toBe(false);
    expect(pane.querySelectorAll('p').length).toBe(5);
    expect(pane.querySelector('[contenteditable], input, textarea')).toBeNull();
    expect((last('settings_set')![1] as { settings: { pinned_on: boolean } }).settings.pinned_on).toBe(true);
    clickAt(root, 49, 124); // 둘째 문단 처음
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', { paragraphId: 'paragraph:1', text: 'X가나다' }]);
    expect(pane.querySelector('p[data-id="paragraph:1"]')!.textContent).toBe('X가나다');
    // 닫기 → 비고 · 다른 문서를 열면 그 문서 청구범위. 아래 settings-changed 는 첫 설정이 아니라 아무 일도 안 한다 —
    // 다시 켜지는 까닭은 이 앞에서 단추를 눌러 pinnedWanted 가 참이 된 것(설정 pinned_on 은 시작할 때 씨앗일 뿐).
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    q(root, '[data-action="close-document"]').click();
    await settle(10);
    expect(pane.querySelectorAll('p').length).toBe(0);
    expect(pane.hidden).toBe(true);
    handlers.get('settings-changed')!({ payload: { ...SETTINGS, zoom: 1, pinned_on: true } });
    texts = ['【청구범위】', '【청구항 1】', '다른 문서'];
    q(root, '[data-action="open"]').click();
    await settle(10);
    expect(pane.hidden).toBe(false);
    expect([...pane.querySelectorAll('p')].map((p) => p.textContent)).toEqual(['【청구범위】', '【청구항 1】', '다른 문서']);
    await settle(500);
  });

  test('고정 창: 탭의 문서가 다른 문서로 바뀌면 새 문서의 청구범위에서 다시 시작한다', async () => {
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'offsetTop');
    Object.defineProperty(HTMLElement.prototype, 'offsetTop', {
      configurable: true,
      get(this: HTMLElement) {
        return this.parentElement ? [...this.parentElement.children].indexOf(this) * 20 : 0;
      },
    });
    try {
      texts = ['【발명의 설명】', '가', '나', '【청구범위】', '【청구항 1】'];
      settingsAnswer = { ...SETTINGS, zoom: 1 };
      historyAnswer = [{ saved: '2026-10-24 13:00:00', size: 4096 }];
      const root = await open();
      await settle(10);
      q(root, '[data-action="pinned"]').click();
      await settle(10);
      const body = root.querySelector<HTMLElement>('.pinned-body')!;
      expect(body.scrollTop).toBe(60); // 문서 A: 청구범위(넷째 문단)에서 시작
      body.scrollTop = 0; // 청구범위에서 멀어졌다
      texts = ['머리', '【청구범위】', '【청구항 1】', '다른 문서'];
      historyOpened = view(texts); // 같은 탭의 보기가 다른 문서로 바뀐다(clearDocument 를 거치지 않는다)
      q(root, '[data-action="history"]').click();
      await settle(10);
      root.querySelector<HTMLButtonElement>('.history-open')!.click();
      await settle(10);
      expect(body.querySelector('p[data-id="paragraph:3"]')!.textContent).toBe('다른 문서');
      expect(body.scrollTop, '새 문서의 청구범위(둘째 문단)에서 시작').toBe(20);
      await settle(500);
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, 'offsetTop', original);
    }
  });

  test('고정 창: 끄고 설정 저장이 끝나기 전에 판이 와도 닫힌 채다', async () => {
    texts = ['【청구범위】', '가나다'];
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    const root = await open();
    await settle(10);
    const pane = root.querySelector<HTMLElement>('.editor-pinned')!;
    expect(pane.hidden).toBe(false);
    let release = () => {};
    settingsGate = new Promise<void>((resolve) => (release = resolve));
    q(root, '[data-action="pinned"]').click(); // 끈다 — 저장은 아직 끝나지 않았다
    clickAt(root, 63, 104);
    type(root, 'X');
    await settle(500); // 고침 → 새 판이 온다
    expect(pane.hidden).toBe(true);
    release();
    await settle(10);
    expect(pane.hidden).toBe(true);
  });

  test('고정 창: 표제 문단을 누르고 치면 표제 뒤 첫 본문 문단 처음에 들어간다', async () => {
    texts = ['【청구범위】', '【청구항 1】', '가나다'];
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    const root = await open();
    await settle(10);
    root.querySelector<HTMLElement>('.pinned-body p[data-id="paragraph:1"]')!.click();
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:2', text: 'X가나다' })]);
  });

  test('고정 창: 설정 pinned_on 이 참이면 문서를 열 때 켜진다', async () => {
    settingsAnswer = { ...SETTINGS, pinned_on: true, pinned_height: 300 };
    const root = await open();
    await settle(10);
    const pane = root.querySelector<HTMLElement>('.editor-pinned')!;
    expect(pane.hidden).toBe(false);
    expect(pane.style.height).toBe('300px');
    expect(q(root, '[data-action="pinned"]').getAttribute('aria-pressed')).toBe('true');
    await settle(500);
  });

  test('설정 창(⌘,): 값을 고쳐 저장하면 한 번에 저장 · 잘못된 칸은 앞 값', async () => {
    settingsAnswer = SETTINGS;
    const root = await open();
    await settle(10);
    keyDown(',');
    const form = root.querySelector<HTMLFormElement>('.settings-ask')!;
    form.querySelector<HTMLInputElement>('[name="days"]')!.value = '7';
    form.querySelector<HTMLInputElement>('[name="keep"]')!.value = '';
    form.querySelector<HTMLInputElement>('[name="zoom"]')!.value = '150';
    form.querySelector<HTMLInputElement>('[name="marks"]')!.checked = true;
    form.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await settle(10);
    expect(root.querySelector('.settings-shade')).toBeNull();
    expect((last('settings_set')![1] as { settings: unknown }).settings).toEqual({
      ...SETTINGS,
      history_days: 7,
      history_keep: 10,
      zoom: 1.5,
      marks_default: true,
    });
  });

  test('서열목록 넣기: 단추 → 파일 고르기 · 취소면 그대로 · ST.26 이 아니면 알림', async () => {
    const root = await open();
    await settle(10);
    const button = q(root, '[data-action="sequence-list"]') as HTMLButtonElement;
    expect(button.disabled).toBe(false);
    sequenceAnswer = 'cancel';
    button.click();
    await settle(10);
    expect(calls.filter(([c]) => c === 'editor_insert_sequence_listing').length).toBe(1);
    expect(root.querySelector('.editor-status')!.textContent).not.toContain('넣었습니다');
    expect(glyphs(root)).not.toContain('서열목록');
    sequenceAnswer = { code: 'unsupported_format', phase: 'sequence_listing', details: { reason: 'sequence_not_st26' } };
    button.click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('ST.26(XML) 서열목록 파일이 아닙니다');
    sequenceAnswer = 'insert';
    button.click();
    await settle(10);
    expect(glyphs(root)).toContain('【서열목록】서열목록전자파일첨부(/d/seq.xml)');
    expect(root.querySelector('.editor-status')!.textContent).toContain('서열목록을 넣었습니다');
  });

  test('상용구: 창에서 넣기 → 커서 자리에(붙여넣기와 같은 길) · 새 상용구는 설정에 · ⌘K 에 「상용구: 이름」', async () => {
    settingsAnswer = { ...SETTINGS, zoom: 1 }; // 누를 자리(clickAt)가 배율 1 기준
    const root = await open();
    await settle(10);
    q(root, '[data-action="snippets"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.snippet-insert')!.click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toBe('상용구를 넣을 자리를 먼저 누르세요.');
    clickAt(root, 63, 104);
    q(root, '[data-action="snippets"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.snippet-insert')!.click();
    await settle(10);
    expect(glyphs(root)).toBe('가의견나다라마');
    q(root, '[data-action="snippets"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.snippet-new')!.click();
    const form = root.querySelector<HTMLFormElement>('.snippet-form')!;
    form.querySelector<HTMLInputElement>('[name="name"]')!.value = '맺음';
    form.querySelector<HTMLTextAreaElement>('[name="text"]')!.value = '끝\r\n둘째 줄';
    form.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await settle(10);
    expect((last('settings_set')![1] as { settings: { snippets: unknown } }).settings.snippets).toEqual([
      { name: '첫머리', text: '의견' },
      { name: '맺음', text: '끝\n둘째 줄' },
    ]);
    root.querySelector<HTMLButtonElement>('.snippet-shade .batch-close')!.click();
    keyDown('k');
    const items = [...root.querySelectorAll('.palette-list li')].map((li) => li.textContent);
    expect(items).toContain('상용구: 맺음');
    await settle(500);
  });

  test('읽기 전용으로 열기: 고칠 수 없고 까닭을 알린다 · 이전 판 목록 → 열기는 목록 차례로', async () => {
    const root = await open();
    q(root, '[data-action="open-read-only"]').click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('읽기 전용(원본 보호)');
    clickAt(root, 63, 104);
    type(root, 'X');
    await settle(10);
    expect(glyphs(root)).toBe('가나다라마');
    expect(root.querySelector('.editor-status')!.textContent).toContain('읽기 전용으로 연 문서입니다');

    q(root, '[data-action="history"]').click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('이전 판이 없습니다');
    historyAnswer = [
      { saved: '2026-10-24 13:00:00', size: 4096 },
      { saved: '2026-10-24 11:00:00', size: 2048 },
    ];
    q(root, '[data-action="history"]').click();
    await settle(10);
    const rows = [...root.querySelectorAll('.history-shade tbody tr')].map((tr) => tr.textContent);
    expect(rows).toEqual(['2026-10-24 13:00:004 KB열기', '2026-10-24 11:00:002 KB열기']);
    root.querySelectorAll<HTMLButtonElement>('.history-open')[1].click();
    await settle(10);
    expect(last('editor_history_open')).toEqual(['editor_history_open', { index: 1 }]);
  });

  test('저장 뒤 되읽기가 어긋나면 까닭을 사람 말로 알린다', async () => {
    const root = await open();
    saveError = { code: 'verification_failed', phase: 'save_verify', details: { reason: 'save_verify:text' } };
    q(root, '[data-action="save"]').click();
    await settle(10);
    const line = root.querySelector<HTMLElement>('.editor-error')!;
    expect(line.textContent).toContain('저장한 파일의 글이 화면과 다릅니다');
    // 다른 일이 된 것은 이 실패와 상관없다 · 같은 일이 되면 옛 실패 줄을 걷는다.
    q(root, '[data-action="fin"]').click();
    await settle(10);
    expect(last('editor_export_fin')).toBeDefined();
    expect(line.hidden).toBe(false);
    saveError = null;
    q(root, '[data-action="save"]').click();
    await settle(10);
    expect(line.hidden).toBe(true);
  });

  test('HLT 만들기가 읽지 못하는 그림으로 멈추면 그 까닭을 사람 말로 알린다(코드 · phase 만 내지 않는다)', async () => {
    const root = await open();
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((async (command: string, args?: Record<string, unknown>) => {
      if (command === 'editor_import') throw { code: 'structure_invalid', phase: 'docx_relationships', details: { reason: 'picture_unreadable' } };
      return base(command, args);
    }) as never);
    q(root, '[data-action="import"]').click();
    await settle(10);
    expect(root.querySelector('.editor-error')!.textContent).toContain('서안이 읽지 못하는 그림(EMF 등)');
  });

  test('불러온 원고에서 옮기지 못한 것: 종류와 자리를 보이고 · 「가기」는 창을 접고 그 문단으로 · 다른 문서를 열면 걷는다', async () => {
    texts = ['【기술분야】', '받침대에 관한 것이다.', '다리는 둘이다.'];
    const root = await open();
    importNotesAnswer = [
      { kind: 'footnote', count: 2, place: '「다리는 둘이다.」 문단', message: '각주 · 미주 <2>곳은 옮기지 않았습니다' },
      { kind: 'header_footer', count: 1, place: '', message: '머리말 · 꼬리말 1곳은 옮기지 않았습니다' },
    ];
    q(root, '[data-action="import"]').click();
    await settle(10);
    const shade = root.querySelector<HTMLElement>('.import-notes-shade')!;
    const rows = [...shade.querySelectorAll('tbody tr')].map((row) => [...row.querySelectorAll('td')].map((cell) => cell.textContent));
    expect(rows).toEqual([
      ['각주 · 미주 <2>곳은 옮기지 않았습니다', '「다리는 둘이다.」 문단', '가기'],
      ['머리말 · 꼬리말 1곳은 옮기지 않았습니다', '', ''],
    ]);

    shade.querySelector<HTMLButtonElement>('.table-go')!.click();
    expect(shade.hidden).toBe(true);
    type(root, '새 ');
    await settle(500);
    expect((last('editor_replace_text')![1] as { paragraphId: string }).paragraphId).toBe('paragraph:2');

    // 접어 둔 사이 그 문단을 고쳤으면 엉뚱한 데로 가지 않는다.
    q(root, '.review-reopen').click();
    expect(shade.hidden).toBe(false);
    shade.querySelector<HTMLButtonElement>('.table-go')!.click();
    expect([shade.hidden, shade.querySelector('tbody td:last-child')!.textContent]).toEqual([false, '그 문단이 없습니다']);

    importNotesAnswer = [{ kind: 'header_footer', count: 1, place: '', message: '머리말 · 꼬리말 1곳은 옮기지 않았습니다' }];
    q(root, '[data-action="import"]').click();
    await settle(10);
    expect(root.querySelector('.import-notes-shade'), '머리말 · 꼬리말뿐이면 창을 띄우지 않는다').toBeNull();
    expect(root.querySelector('.editor-status')!.textContent).toBe('머리말 · 꼬리말 1곳은 옮기지 않았습니다');
  });

  test('연 최종본에서 못 읽은 번호 문단은 열 때 알리고 직접 넣으라고 하지 않는다 · 서열목록뿐이면 상태 줄로만', async () => {
    const unread = { kind: 'unread_paragraph', count: 1, place: '', message: '번호 문단 1곳을 읽지 못했습니다: 【0002】' };
    const sequence = { kind: 'sequence_list', count: 1, place: '', message: '【서열목록】은 옮기지 않았습니다' };
    importNotesAnswer = [unread, sequence];
    const root = await open();
    const shade = root.querySelector<HTMLElement>('.import-notes-shade')!;
    expect(shade.querySelector('strong')!.textContent).toBe('제출파일에서 읽지 못한 것');
    expect(shade.querySelector('p')!.textContent).not.toContain('직접 넣으세요');
    expect([...shade.querySelectorAll('tbody tr')].map((row) => row.firstElementChild!.textContent)).toEqual([unread.message, sequence.message]);

    importNotesAnswer = [sequence];
    const quiet = await open();
    expect(quiet.querySelector('.import-notes-shade')).toBeNull();
    expect(quiet.querySelector('.editor-status')!.textContent).toBe(sequence.message);
  });

  test('⌘K 명령 찾기: 툴바 · 도구를 이름으로 거르고 ↑↓ Enter 로 실행 · Esc 로 닫기', async () => {
    texts = ['【청구범위】', '【청구항 1】', '장치.'];
    const root = await open();
    const key = (target: EventTarget, k: string, meta = false) =>
      target.dispatchEvent(new KeyboardEvent('keydown', { key: k, metaKey: meta, bubbles: true }));
    key(document, 'k', true);
    const field = root.querySelector<HTMLInputElement>('.palette-text')!;
    expect(document.activeElement).toBe(field);
    const items = () => [...root.querySelectorAll('.palette-list li')].map((li) => li.textContent);
    expect(items()).toContain('문서 통계');
    expect(items()).toContain('저장');
    field.value = '번호 다시';
    field.dispatchEvent(new Event('input'));
    // 설명(툴바 단추의 title)으로도 걸린다 — 「도구」 단추 설명에 「번호 다시 매기기」가 있다.
    // 이름에 든 것이 먼저 · 설명에만 든 것(「도구」 단추 설명의 「번호 다시 매기기」)은 뒤.
    expect(items()).toEqual(['청구항 번호 다시 매기기…', '도면 번호 다시 매기기…', '도구']);
    key(field, 'ArrowDown');
    expect(root.querySelector('.palette-list li.active')!.textContent).toBe('도면 번호 다시 매기기…');
    key(field, 'ArrowDown');
    key(field, 'ArrowDown');
    expect(root.querySelector('.palette-list li.active')!.textContent, '끝에서 처음으로').toBe('청구항 번호 다시 매기기…');
    key(field, 'Escape');
    expect(root.querySelector('.palette-shade')).toBeNull();
    key(document, 'k', true);
    const again = root.querySelector<HTMLInputElement>('.palette-text')!;
    again.value = '통계';
    again.dispatchEvent(new Event('input'));
    key(again, 'Enter');
    await settle(10);
    expect(root.querySelector('.palette-shade')).toBeNull();
    expect(root.querySelector('.stats-shade strong')!.textContent).toBe('문서 통계');
  });

  test('툴바: 묶음 이름 · 보이는 단추 아이콘이 겹치지 않는다 · 예전 data-action 은 모두 남는다', async () => {
    const root = await open();
    const groups = [...root.querySelectorAll('.editor-toolbar .tb-group')].map((group) => group.getAttribute('aria-label'));
    expect(groups).toEqual(['파일', '편집', '글자', '문단', '넣기', '보기', '도구', '보정(OA 대응)', '내보내기', '도움말']);
    const icons = [...root.querySelectorAll('.editor-toolbar .tb-group button svg')].map((svg) => svg.innerHTML);
    expect(new Set(icons).size, '같은 아이콘을 두 단추가 쓰지 않는다').toBe(icons.length);
    const kept = ['open', 'new-opinion', 'import', 'source', 'tools', 'batch', 'new-tab', 'save', 'save-as', 'close-document', 'undo', 'redo', 'find',
      'align-justified', 'align-center', 'align-left', 'indent', 'outdent', 'math', 'chem', 'table', 'marks', 'pdf', 'docx', 'fin', 'review', 'amend-marks', 'basis', 'amend'];
    for (const action of kept) expect(root.querySelector(`[data-action="${action}"]`), action).not.toBeNull();
    // 새로 만들기 ▾ = 새 의견서 · HLT 만들기 · 새 탭
    q(root, '[data-action="new-menu"]').click();
    await settle(10);
    const items = menus[menus.length - 1] as unknown as { text: string; action: () => void }[];
    expect(items.map((item) => item.text)).toEqual(['새 의견서', '새 명세서…', '워드/XML로 HLT 만들기…', '새 탭']);
  });

  test('메뉴 막대 → 화면: 툴바 단추 · 도구 · 도움말 · 꺼진 단추는 문서를 먼저', async () => {
    const root = await open();
    const send = async (payload: string) => {
      handlers.get('menu-action')!({ payload });
      await settle(10);
    };
    await send('action:find');
    expect(root.querySelector<HTMLElement>('.find-bar')!.hidden).toBe(false);
    await send('tool:문서 통계');
    expect(root.querySelector('.stats-shade strong')!.textContent).toBe('문서 통계');
    await send('tool:보정 전후 대비표…');
    expect(calls.some(([command]) => command === 'editor_export_comparison_table')).toBe(true);
    expect(root.querySelector('.editor-status')!.textContent).toContain('보정 전후 대비표를 저장했습니다.');
    await send('help:shortcuts');
    expect(root.querySelector('.shortcut-shade strong')!.textContent).toBe('단축키 모음');
    await send('help:tours');
    expect(root.querySelector('.help-shade')).not.toBeNull();
    root.querySelector<HTMLButtonElement>('[data-action="save"]')!.disabled = true;
    await send('action:save');
    expect(root.querySelector('.editor-status')!.textContent).toBe('「저장」: 문서를 먼저 여세요.');
  });

  test('보정서 상태: 목록 · 제출을 제외하면 요지 변경 경고 · 바꾼 것만 보낸다', async () => {
    const root = await open();
    handlers.get('menu-action')!({ payload: 'tool:보정서 상태…' });
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.amend-states')!;
    expect(box.textContent).toContain('a_1.dta');
    const selects = [...box.querySelectorAll<HTMLSelectElement>('select')];
    expect(selects.map((select) => select.value)).toEqual(['submitted', 'excluded']);
    selects[0].value = 'excluded';
    selects[0].dispatchEvent(new Event('change'));
    expect(box.querySelector('.amend-states-warning')!.textContent).toContain('요지 변경');
    selects[1].value = 'deleted';
    selects[1].dispatchEvent(new Event('change'));
    expect(box.querySelector('.amend-states-warning')!.textContent).toContain('완전히 지웁니다');
    box.requestSubmit();
    await settle(10);
    const sent = calls.find(([command]) => command === 'editor_set_fin_amendments')!;
    expect(sent[1]).toEqual({ states: [['a_1.dta', 'excluded'], ['a_2.dta', 'deleted']] });
    expect(root.querySelector('.editor-status')!.textContent).toContain('보정서 상태를 바꿨습니다(2건)');
  });

  test('메뉴 막대(Rust)의 이름 · 할 일이 화면과 맞다', async () => {
    const source = (await import('../src-tauri/src/menu.rs?raw')).default;
    const root = await open();
    const actions = [...source.matchAll(/action\("([a-z-]+)"/g), ...source.matchAll(/"action:([a-z-]+)"/g)].map((m) => m[1]);
    expect(actions.length).toBeGreaterThan(15);
    for (const action of actions) expect(root.querySelector(`[data-action="${action}"]`), action).not.toBeNull();
    const tools = [...source.slice(source.indexOf('pub const TOOLS'), source.indexOf('];')).matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    q(root, '[data-action="tools"]').click();
    await settle(10);
    // 「상시 점검 표시」는 체크 표시가 붙는 화면 설정 — 메뉴 막대에는 없다.
    const menu = (menus[menus.length - 1] as unknown as { text: string }[]).map((item) => item.text).filter((text) => !text.endsWith('상시 점검 표시'));
    expect(tools).toEqual(menu);
  });

  test('도움말: 기능 투어 목록 → 투어(비추기 · 말풍선 · 다음/이전/Esc) · 찾기 투어는 끝나면 찾기 막대를 되돌린다', async () => {
    const root = await open();
    q(root, '[data-action="help"]').click();
    await settle(10);
    const list = [...root.querySelectorAll<HTMLButtonElement>('.help-tour')];
    expect(list.length).toBe(21);
    expect(list[0].querySelector('strong')!.textContent).toBe('전체 둘러보기');
    expect([...root.querySelectorAll('.help-ask h3')].map((h) => h.textContent)).toEqual(['처음이라면', '파일', '편집', '보기', '도구', '점검', '보정(OA 대응)']);
    expect(root.querySelector('.tour-invite'), '도움말을 열면 처음 실행 권유는 닫힌다').toBeNull();
    list.find((button) => button.dataset.tour === 'find')!.click();
    expect(root.querySelector('.help-shade')).toBeNull();
    const bar = root.querySelector<HTMLElement>('.find-bar')!;
    expect(bar.hidden, '찾기 투어가 막대를 연다').toBe(false);
    const title = () => root.querySelector('.tour-title')!.textContent;
    const count = () => root.querySelector('.tour-count')!.textContent;
    expect([title(), count()]).toEqual(['찾을 글', '찾기 옵션(단어 · 정규식) · 1/4']);
    q(root, '.tour-next').click();
    expect(title()).toBe('단어');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    expect(title()).toBe('정규식');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    expect(title()).toBe('단어');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(root.querySelector('.tour')).toBeNull();
    expect(bar.hidden, '열어 둔 찾기 막대를 되돌린다').toBe(true);
  });

  test('투어: 모든 단계의 대상이 화면에 있다(화면을 바꾸면 투어가 깨지지 않게)', async () => {
    const { TOURS } = await import('./tour');
    const root = await open();
    for (const tour of TOURS) {
      for (const step of tour.steps) {
        expect(root.querySelector(step.target), `${tour.title} · ${step.title} · ${step.target}`).not.toBeNull();
      }
    }
  });

  test('처음 실행: 투어 권유 띠 · 닫으면 다음엔 없다', async () => {
    localStorage.clear();
    let root = await open();
    expect(root.querySelector('.tour-invite')).not.toBeNull();
    q(root, '.tour-invite-close').click();
    expect(root.querySelector('.tour-invite')).toBeNull();
    root = await open();
    expect(root.querySelector('.tour-invite')).toBeNull();
    localStorage.clear();
    root = await open();
    q(root, '.tour-invite-go').click();
    expect(root.querySelector('.tour-count')!.textContent).toBe('전체 둘러보기 · 1/11');
    q(root, '.tour-end').click(); // 투어 키 듣기를 풀어 다음 테스트에 새지 않게
  });

  test('투어: 상시 점검 띠가 숨어 있으면(의견서 · 끔) 그 자리를 비추지 않고 안내만 · 보이면 비춘다', async () => {
    const rect = HTMLElement.prototype.getBoundingClientRect;
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      const size = this.classList.contains('live-strip') && !this.hidden ? 100 : 0;
      return { left: 10, top: 10, right: 10 + size, bottom: 10 + size, width: size, height: size, x: 10, y: 10, toJSON() {} } as DOMRect;
    };
    try {
      for (const shown of [false, true]) {
        localStorage.clear();
        liveApplies = shown;
        liveIssues = [issueOf('error', 'paragraph:0')];
        const root = await open();
        await settle(10);
        expect(strip(root).hidden).toBe(!shown);
        q(root, '.tour-invite-go').click();
        for (let i = 0; i < 12 && root.querySelector('.tour-title')!.textContent !== '상시 점검'; i += 1) q(root, '.tour-next').click();
        expect(root.querySelector('.tour-title')!.textContent).toBe('상시 점검');
        expect(root.querySelector<HTMLElement>('.tour-hole')!.hidden, shown ? '보이면 비춘다' : '숨은 자리는 비추지 않는다').toBe(!shown);
        expect(root.querySelector<HTMLElement>('.tour-note')!.hidden).toBe(shown);
        q(root, '.tour-end').click();
        await settle(500); // 지연 저장이 다음 문서를 바꾸지 않게
      }
    } finally {
      HTMLElement.prototype.getBoundingClientRect = rect;
    }
  });

  test('find range: 상세설명만 · 청구항만 (replace-all too) · 고른 곳만 frozen at pick time · kept when typing anew', async () => {
    texts = ['【발명의 설명】', '가나가나가', '【청구범위】', '【청구항 1】', '가나', '【요약서】', '가'];
    const root = await open();
    q(root, '[data-action="find"]').click();
    const field = root.querySelector<HTMLInputElement>('.find-text')!;
    const range = root.querySelector<HTMLSelectElement>('.find-range')!;
    const label = root.querySelector('.find-count')!;
    const pick = (value: string) => {
      range.value = value;
      range.dispatchEvent(new Event('change'));
    };
    const next = async () => {
      q(root, '[data-action="find-next"]').click();
      await settle(10);
    };
    field.value = '가';
    await next();
    expect(label.textContent).toMatch(/^1 \/ 5/);
    pick('claims');
    await next();
    expect(label.textContent).toMatch(/^청구항 · 1 \/ 1/);
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    const replaced = last('editor_replace')![1] as { matches: { paragraph_id: string }[] };
    expect(replaced.matches.map((m) => m.paragraph_id)).toEqual(['paragraph:4']);
    expect(label.textContent).toBe('청구항 · 1곳 바꿈');
    pick('description');
    await next();
    expect(label.textContent).toMatch(/^상세설명 · \d \/ 3/);
    // 새로 쳐도 고른 범위는 남는다(보정안 번호 범위만 풀린다).
    field.value = '가';
    field.dispatchEvent(new Event('input'));
    await next();
    expect(range.value).toBe('description');
    expect(label.textContent).toMatch(/\/ 3/);
    // 고른 곳만: 둘째 문단 1..3(「나가」)을 고르고 고른다 → 그 안의 「가」 하나 · 다음 찾기로 선택이 옮겨 가도 그대로.
    clickAt(root, 63, 124);
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0, shiftKey: true, clientX: 87 * SCALE, clientY: 124 * SCALE }),
    );
    pick('span');
    await next();
    expect(label.textContent).toMatch(/^고른 곳 · 1 \/ 1/);
    await next();
    expect(label.textContent).toMatch(/^고른 곳 · 1 \/ 1 · …가나가나가…/);
    // 범위를 고른 뒤 쪽에서 다른 곳(청구항 「가나」)을 골라도 모두 바꾸기는 얼린 범위 안만.
    clickAt(root, 51, 184);
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0, shiftKey: true, clientX: 75 * SCALE, clientY: 184 * SCALE }),
    );
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    expect(last('editor_replace')![1]).toEqual(
      expect.objectContaining({ matches: [expect.objectContaining({ paragraph_id: 'paragraph:1', start: 2, end: 3 })] }),
    );
    await settle(500);
  });

  test('find range: 고른 곳만 without a selection → hint and back to 전체 · a missing section says so', async () => {
    texts = ['【의견내용】', '가나'];
    const root = await open();
    q(root, '[data-action="find"]').click();
    const range = root.querySelector<HTMLSelectElement>('.find-range')!;
    const label = root.querySelector('.find-count')!;
    range.value = 'span';
    range.dispatchEvent(new Event('change'));
    expect(range.value).toBe('');
    expect(label.textContent).toContain('범위를 먼저 고르세요');
    range.value = 'claims';
    range.dispatchEvent(new Event('change'));
    root.querySelector<HTMLInputElement>('.find-text')!.value = '가';
    q(root, '[data-action="find-next"]').click();
    await settle(10);
    expect(label.textContent).toBe('이 문서에는 청구항 절이 없습니다');
  });

  test('제출 전 점검: issues → window (가기 folds it and goes · 멈추기 stops) · 그래도 만들기 makes · none → straight to the file', async () => {
    const root = await open();
    const make = async () => {
      q(root, '[data-action="fin"]').click();
      await settle(10);
    };
    await make(); // 걸린 것이 없다 → 창 없이 바로
    expect(root.querySelector('.submit-ask')).toBeNull();
    expect(calls.filter(([c]) => c === 'editor_export_fin').length).toBe(1);
    submitAnswer = [
      { kind: 'figure_missing', paragraph_id: 'paragraph:1', detail: '「도 5」을 말하는데 【도 5】 도면이 없습니다' },
      { kind: 'unnumbered', paragraph_id: null, detail: '식별번호가 하나도 없습니다 — 「문단번호 넣기」를 누르세요' },
      { kind: 'sign_names', paragraph_id: 'paragraph:0', detail: '부호 10: 몸체(3) · 본체(1)' },
      { kind: 'sign_shared', paragraph_id: 'paragraph:0', detail: '「몸체」: 부호 10(4) · 20(1)' },
      { kind: 'title_format', code: 'E-266', paragraph_id: 'paragraph:0', detail: '한글 명칭 오른쪽에 {영문 명칭}을 함께 씁니다' },
    ];
    await make();
    let box = root.querySelector<HTMLFormElement>('.submit-ask')!;
    expect(box.textContent).toContain('제출 전 점검 — 5건');
    // 매뉴얼 오류코드가 있는 줄만 코드 칩을 단다.
    expect([...box.querySelectorAll('.submit-code')].map((c) => c.textContent)).toEqual(['E-266']);
    expect([...box.querySelectorAll('legend')].map((l) => l.textContent)).toEqual([
      '빈 식별번호',
      '도면이 없는 「도 N」',
      '같은 부호 · 다른 이름(괄호 안 = 쓰인 수)',
      '같은 이름 · 다른 부호(한두 번만 다른 부호)',
      '발명의 명칭 꼴(한글{English})',
    ]);
    expect(box.querySelectorAll('.submit-go').length).toBe(4); // 문서 전체의 일은 「가기」가 없다
    box.querySelector<HTMLButtonElement>('.submit-go')!.click();
    expect(box.hidden).toBe(true);
    type(root, 'X');
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:1', text: 'X라마' })]);
    q(root, '.review-reopen').click();
    expect(box.hidden).toBe(false);
    q(box, '.item-cancel').click();
    await settle(10);
    expect(root.querySelector('.submit-ask')).toBeNull();
    expect(root.querySelector('.review-reopen')).toBeNull();
    expect(calls.filter(([c]) => c === 'editor_export_fin').length).toBe(1);
    expect(root.querySelector('.editor-status')!.textContent).toContain('멈췄습니다');
    await make();
    box = root.querySelector<HTMLFormElement>('.submit-ask')!;
    box.requestSubmit();
    await settle(10);
    expect(calls.filter(([c]) => c === 'editor_export_fin').length).toBe(2);
    // 대표도 없음은 창을 띄우지 않고 만든 뒤 알림만.
    submitAnswer = [{ kind: 'representative_missing', paragraph_id: null, detail: '【대표도】가 없습니다' }];
    await make();
    expect(root.querySelector('.submit-ask')).toBeNull();
    expect(calls.filter(([c]) => c === 'editor_export_fin').length).toBe(3);
    expect(root.querySelector('.editor-status')!.textContent).toContain('알림: 【대표도】가 없습니다');
  });

  test('제출 전 점검: 띄어쓰기 · 「한 칸으로 모두 고치기」 fixes once and drops only the double-space rows', async () => {
    const root = await open();
    submitAnswer = [
      { kind: 'spacing', paragraph_id: 'paragraph:0', detail: '공백 두 칸: 「있다.␣␣다음」' },
      { kind: 'spacing', paragraph_id: 'paragraph:1', detail: '전각 공백: 「가□나」' },
    ];
    q(root, '[data-action="fin"]').click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.submit-ask')!;
    expect(box.querySelector('legend')!.textContent).toContain('띄어쓰기');
    submitAnswer = [submitAnswer[1]]; // 고친 뒤 다시 점검한 답
    q(box, '.submit-fix-spaces').click();
    await settle(10);
    expect(calls.filter(([c]) => c === 'editor_fix_double_spaces').length).toBe(1);
    expect([...box.querySelectorAll('li')].map((li) => li.textContent)).toEqual(['가기 전각 공백: 「가□나」']);
    expect(box.querySelector('.submit-fix-spaces')).toBeNull();
    expect(box.textContent).toContain('한 칸으로 고쳤습니다');
    q(box, '.item-cancel').click();
    await settle(10);
    // 표 칸은 고치지 않는다 — 다시 점검해도 남은 줄은 두고 알린다.
    const cell = { kind: 'spacing', paragraph_id: 'paragraph:2', detail: '공백 두 칸: 「칸␣␣글」' };
    submitAnswer = [cell];
    q(root, '[data-action="fin"]').click();
    await settle(10);
    const again = root.querySelector<HTMLFormElement>('.submit-ask')!;
    q(again, '.submit-fix-spaces').click();
    await settle(10);
    expect(again.querySelectorAll('li').length).toBe(1);
    expect(again.textContent).toContain('표 칸 1곳은 직접 고치세요');
    q(again, '.item-cancel').click();
    await settle(10);
    // 공백 두 칸이 없으면 단추도 없다.
    submitAnswer = [{ kind: 'spacing', paragraph_id: 'paragraph:1', detail: '전각 공백: 「가□나」' }];
    q(root, '[data-action="fin"]').click();
    await settle(10);
    expect(root.querySelector('.submit-ask .submit-fix-spaces')).toBeNull();
  });

  test('amendment base: 연 뒤 고친 것 by default · 원출원 re-asks with original (marks and basis) · messages name the base', async () => {
    const root = await open();
    marksAnswer = { paragraphs: [], changed: [], added: [], removed: [] };
    q(root, '[data-action="amend-marks"]').click();
    await settle(10);
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: false, file: false }]);
    expect(root.querySelector('.editor-status')!.textContent).toContain('연 뒤 고친 것이 없습니다');
    marksAnswer = { paragraphs: [{ id: 'paragraph:0', inserted: [[0, 1]], deleted: [] }], changed: ['【0001】'], added: [], removed: [] };
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    base.value = 'original';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: true, file: false }]);
    expect(root.querySelector('.editor-status')!.textContent).toBe('보정 표시(원출원) — 바뀐 것: 【0001】');
    q(root, '[data-action="basis"]').click();
    await settle(10);
    expect(last('editor_amendment_basis')).toEqual(['editor_amendment_basis', { original: true }]);
  });

  test('다른 파일: 고르면 보정 표시를 켜고 그 파일에 견준다 · 취소하면 앞 기준 · 상태줄에 파일 이름', async () => {
    const root = await open();
    marksAnswer = { paragraphs: [], changed: ['【0002】'], added: [], removed: [] };
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    const pick = async (value: string) => {
      base.value = value;
      base.dispatchEvent(new Event('change'));
      await settle(10);
    };
    await pick('file'); // 취소
    expect(base.value).toBe('');
    expect(calls.some(([c]) => c === 'editor_amendment_marks')).toBe(false);
    compareAnswer = '1차본.HLT';
    await pick('file');
    expect(q(root, '[data-action="amend-marks"]').getAttribute('aria-pressed')).toBe('true');
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: false, file: true }]);
    expect(root.querySelector('.editor-status')!.textContent).toBe('보정 표시(파일: 1차본.HLT) — 바뀐 것: 【0002】');
    await pick('original');
    compareAnswer = null;
    await pick('file'); // 취소 → 원출원으로
    expect(base.value).toBe('original');
  });

  test('대비표: 기본 기준은 옛 길 그대로 · 고른 기준(원출원 · 다른 파일)은 base 와 기준 이름을 넘긴다', async () => {
    const root = await open();
    const send = async () => {
      handlers.get('menu-action')!({ payload: 'tool:보정 전후 대비표…' });
      await settle(10);
    };
    await send();
    expect(last('editor_export_comparison_table')).toEqual(['editor_export_comparison_table', { base: null, baseName: null }]);
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    base.value = 'original';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    await send();
    expect(last('editor_export_comparison_table')).toEqual(['editor_export_comparison_table', { base: 'original', baseName: '원출원' }]);
    marksAnswer = { paragraphs: [], changed: [], added: [], removed: [] };
    compareAnswer = '1차본.HLT';
    base.value = 'file';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    await send();
    expect(last('editor_export_comparison_table')).toEqual(['editor_export_comparison_table', { base: 'file', baseName: '파일: 1차본.HLT' }]);
  });

  test('기준을 이전 판으로 고르면 이전 판 창이 고르기 모드로 열리고 보정 표시가 그 판에 견준 것이다', async () => {
    const root = await open();
    historyAnswer = [
      { saved: '2026-10-24 13:00:00', size: 4096 },
      { saved: '2026-10-24 11:00:00', size: 2048 },
    ];
    compareHistoryAnswer = '이전 판 — 2026-10-24 11:00:00';
    marksAnswer = { paragraphs: [], changed: ['【0002】'], added: [], removed: [] };
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    base.value = 'history';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    const picks = [...root.querySelectorAll<HTMLButtonElement>('.history-shade .history-pick')];
    expect(picks.map((b) => b.textContent)).toEqual(['이 판에 견주기', '이 판에 견주기']);
    picks[1].click();
    await settle(10);
    expect(last('editor_compare_history')).toEqual(['editor_compare_history', { index: 1 }]);
    expect(root.querySelector('.history-shade')).toBeNull();
    expect(q(root, '[data-action="amend-marks"]').getAttribute('aria-pressed')).toBe('true');
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: false, file: true }]);
    expect(root.querySelector('.editor-status')!.textContent).toBe('보정 표시(이전 판 — 2026-10-24 11:00:00) — 바뀐 것: 【0002】');
  });

  test('이전 판 고르기를 취소하면 앞 기준으로 돌아간다(다른 파일 취소와 같다)', async () => {
    const root = await open();
    historyAnswer = [{ saved: '2026-10-24 13:00:00', size: 4096 }];
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    base.value = 'original';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    base.value = 'history';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    q(root, '.history-shade .batch-close').click();
    await settle(10);
    expect(base.value).toBe('original');
    expect(calls.some(([c]) => c === 'editor_compare_history')).toBe(false);
  });

  test('고친 곳 이동은 고른 기준을 따른다: 원출원이면 원출원에 견줘 바뀐 곳 · 파일이면 그 파일에', async () => {
    texts = ['가', '나', '다', '라'];
    const root = await open();
    const key = (k: string) => document.dispatchEvent(new KeyboardEvent('keydown', { key: k, metaKey: true, bubbles: true }));
    const status = () => root.querySelector('.editor-status')!.textContent;
    marksAnswer = {
      paragraphs: [
        { id: 'paragraph:2', inserted: [[0, 1]], deleted: [] },
        { id: 'paragraph:0', inserted: [[0, 1]], deleted: [] },
      ],
      changed: [],
      added: [],
      removed: [],
    };
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    base.value = 'original';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    key(']');
    await settle(10);
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: true, file: false }]);
    expect(status()).toBe('원출원에 견줘 바뀐 곳 1/2');
    compareAnswer = '1차본.HLT';
    base.value = 'file';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    key(']');
    await settle(10);
    expect(last('editor_amendment_marks')).toEqual(['editor_amendment_marks', { original: false, file: true }]);
    expect(status()).toBe('파일: 1차본.HLT에 견줘 바뀐 곳 2/2');
  });

  test('보정 근거: 위 3개 후보만 보이고 나머지는 「더 보기」(체크는 그대로 · 접기)', async () => {
    const root = await open();
    const hit = (number: string, score: number) => ({ number, score, exact: false, quote: `${number} 문장`, figures: [] });
    basisAnswer = [{ claim: 1, added: false, phrases: [{ text: '새 말', hits: ['0001', '0002', '0003', '0004', '0005'].map((n) => hit(n, 0.9)) }] }];
    q(root, '[data-action="basis"]').click();
    await settle(10);
    const more = root.querySelector<HTMLElement>('.basis-more')!;
    const toggle = q(root, '.basis-more-toggle');
    expect(more.hidden).toBe(true);
    expect(more.querySelectorAll('input[type="checkbox"]').length).toBe(2);
    expect(toggle.textContent).toBe('후보 2개 더 보기');
    toggle.click();
    expect(more.hidden).toBe(false);
    expect(toggle.textContent).toBe('후보 접기');
    // 더 본 후보를 고르면 초안에 들어간다.
    const fifth = root.querySelector<HTMLInputElement>('input[data-h="4"]')!;
    fifth.checked = true;
    fifth.dispatchEvent(new Event('change', { bubbles: true }));
    expect(root.querySelector<HTMLTextAreaElement>('.basis-draft')!.value).toContain('【0005】');
    toggle.click();
    expect(more.hidden).toBe(true);
  });

  test('amendment marks: 보정 표시 draws inserted text, deletion wedges and change bars (only for a final .fin)', async () => {
    const root = await open();
    const toggle = root.querySelector<HTMLButtonElement>('[data-action="amend-marks"]')!;
    toggle.click(); // 최종본이 아니다(null) → 꺼지고 알린다
    await settle(10);
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    expect(root.querySelector('.editor-status')!.textContent).toContain('최종본(.fin)');
    marksAnswer = {
      paragraphs: [{ id: 'paragraph:0', inserted: [[1, 3]], deleted: [[0, '지운']] }],
      changed: ['【0001】'],
      added: [],
      removed: ['청구항 2'],
    };
    issuesAnswer = [{ claim: 3, kind: 'removed', cited: [2] }];
    toggle.click();
    await settle(10);
    expect(toggle.getAttribute('aria-pressed')).toBe('true');
    const ins = root.querySelector<HTMLElement>('.nk-ins')!;
    expect(ins.style.left).toBe(`${62 * SCALE}px`); // 「나다」: 글자 1 경계 x = 50 + 12
    expect(ins.style.width).toBe(`${24 * SCALE}px`);
    expect(root.querySelector<HTMLElement>('.nk-del')!.title).toBe('지움: 지운');
    expect(root.querySelectorAll('.nk-chg').length).toBe(1); // 바뀐 문단 줄에만
    const status = root.querySelector('.editor-status')!.textContent!;
    expect(status).toContain('바뀐 것: 【0001】');
    expect(status).toContain('지운 것: 청구항 2');
    expect(status).toContain('청구항 인용 문제 1건');
    toggle.click();
    await settle(10);
    expect(root.querySelector('.nk-ins')).toBeNull();
  });

  test('보정 근거: candidates per new phrase (best ones checked) → draft follows the checks → copy · new opinion', async () => {
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="basis"]')!.click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('최종본(.fin)');
    basisAnswer = [
      {
        claim: 1,
        added: false,
        phrases: [
          {
            text: '고무 바퀴',
            hits: [
              { number: '0002', score: 1, exact: true, quote: '고무 바퀴가 있다.', figures: ['3'] },
              { number: '0003', score: 0.7, exact: false, quote: '바퀴는 고무다.', figures: [] },
            ],
          },
        ],
      },
    ];
    root.querySelector<HTMLButtonElement>('[data-action="basis"]')!.click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.basis-ask')!;
    const checks = [...box.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    expect(checks.map((c) => c.checked)).toEqual([true, false]); // 통째로 든 1위만
    const draft = box.querySelector<HTMLTextAreaElement>('.basis-draft')!;
    expect(draft.value).toContain('단락 【0002】 및 도 3');
    checks[1].checked = true;
    checks[1].dispatchEvent(new Event('change', { bubbles: true }));
    expect(draft.value).toContain('단락 【0002】~【0003】 및 도 3');
    const written: string[] = [];
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text: string) => void written.push(text) }, configurable: true });
    box.querySelector<HTMLButtonElement>('.basis-copy')!.click();
    await settle(10);
    expect(written[0]).toBe(draft.value);
    expect(root.querySelector('.basis-ask')).toBeNull();
    root.querySelector<HTMLButtonElement>('[data-action="basis"]')!.click();
    await settle(10);
    const again = root.querySelector<HTMLFormElement>('.basis-ask')!;
    const text = again.querySelector<HTMLTextAreaElement>('.basis-draft')!.value;
    again.querySelector<HTMLButtonElement>('.basis-opinion')!.click();
    await settle(10);
    expect(last('editor_new_opinion')).toEqual(['editor_new_opinion', { body: text }]);
  });

  test('보정서: citation problems are listed first — 취소 stops, 그래도 만들기 goes on', async () => {
    texts = ['가나다', '【청구항 3】', '제2항에 있어서'];
    issuesAnswer = [
      { claim: 3, kind: 'removed', cited: [2] },
      { claim: 3, kind: 'and_citation', cited: [1, 2] },
    ];
    const root = await open();
    root.querySelector<HTMLButtonElement>('[data-action="amend"]')!.click();
    await settle(10);
    const box = root.querySelector<HTMLFormElement>('.citation-ask')!;
    expect(box.textContent).toContain('지운 청구항 2');
    expect(box.textContent).toContain('특허로 점검 페이지는 못 잡는 것');
    box.querySelector<HTMLButtonElement>('.item-cancel')!.click();
    await settle(10);
    expect(calls.some(([command]) => command === 'editor_export_amendment')).toBe(false);
    root.querySelector<HTMLButtonElement>('[data-action="amend"]')!.click();
    await settle(10);
    root.querySelector<HTMLFormElement>('.citation-ask')!.requestSubmit();
    await settle(10);
    expect(calls.some(([command]) => command === 'editor_export_amendment')).toBe(true);
    // 다 만들면 상태줄에 보정서 · 보기 자리 — 대비표는 따로 만든다 · 옛 목록 창은 없다.
    issuesAnswer = [];
    amendAnswer = { dta: '/d/보정.dta', fin: '/d/x.fin', order: 1, items: [], view: '/d/보정_보정서.HLT', not_included: ['대표도'] };
    root.querySelector<HTMLButtonElement>('[data-action="amend"]')!.click();
    await settle(10);
    const status = root.querySelector<HTMLElement>('.editor-status')!;
    expect(status.title).toContain('보기 /d/보정_보정서.HLT');
    expect(status.title).toContain('대표도 변경은 이 보정서에 담기지 않았습니다');
    expect(status.title).not.toContain('대비표');
    expect(root.querySelector('.amend-view')).toBeNull();
  });

  test('identification item: right-click submenu → number (next one filled in) → heading + empty paragraph below', async () => {
    texts = ['가나다', '【청구항 1】', '라마'];
    const root = await open();
    clickAt(root, 63, 104); // 첫 문단 가운데 → 아래에 넣는다
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 63 * SCALE, clientY: 104 * SCALE }),
    );
    await settle(10);
    const items = menus.at(-1)!.find((item) => item.text === '식별항목')!.items!;
    expect(items.map((item) => item.text ?? '-')).toEqual([
      '도', '표', '청구항', '수학식', '화학식', '반응식', '참고도', '실시예', '-', '도(범위지정)…', '표준식별항목…',
    ]);
    items.find((item) => item.text === '청구항')!.action!();
    await settle(10);
    const field = root.querySelector<HTMLInputElement>('.item-number')!;
    expect(field.value).toBe('2');
    field.value = '2-1';
    root.querySelector<HTMLFormElement>('.item-ask')!.requestSubmit();
    expect(root.querySelector('.item-hint')!.textContent).toContain('영문과 숫자만');
    field.value = '1'; // 이미 있는 번호 — 넣고 알린다
    root.querySelector<HTMLFormElement>('.item-ask')!.requestSubmit();
    await settle(30);
    expect(last('editor_insert_item')).toEqual([
      'editor_insert_item',
      { paragraphId: 'paragraph:0', before: false, kind: '청구항', numbers: ['1'] },
    ]);
    expect(texts).toEqual(['가나다', '【청구항 1】', '', '【청구항 1】', '라마']);
    expect(root.querySelector('.editor-error')!.textContent).toContain('E-243');
    type(root, '본문'); // 커서는 새 빈 문단에
    await settle(500);
    expect(texts[2]).toBe('본문');
  });

  test('식별항목 입력(매뉴얼 4.5.3): 도는 앞 · 뒤 사이 빈 번호면 커서 자리 · 없으면 【도면】 끝 · 도(범위지정) · 표준식별항목', async () => {
    texts = ['【발명의 설명】', '가나다', '【청구범위】', '【청구항 1】', '라마', '【도면】', '【도 1】', '', '【도 3】', ''];
    const root = await open();
    const menu = async (y: number) => {
      clickAt(root, 63, y);
      root.querySelector('.nk-page')!.dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 63 * SCALE, clientY: y * SCALE }),
      );
      await settle(10);
      return menus.at(-1)!.find((item) => item.text === '식별항목')!.items!;
    };
    const lineY = (index: number) => 104 + 20 * index; // 한 줄 문단마다 20pt
    // 【도 1】 아래(1 과 3 사이) → 2 를 커서 자리에.
    (await menu(lineY(7))).find((item) => item.text === '도')!.action!();
    await settle(10);
    expect(root.querySelector<HTMLInputElement>('.item-number')!.value).toBe('2');
    root.querySelector<HTMLFormElement>('.item-ask')!.requestSubmit();
    await settle(30);
    expect(last('editor_insert_item')![1]).toEqual(expect.objectContaining({ paragraphId: 'paragraph:7', numbers: ['2'] }));
    // 빈 번호가 없는 자리(첫 문단) → 다음 번호(4)를 【도면】 끝에.
    (await menu(lineY(1))).find((item) => item.text === '도')!.action!();
    await settle(10);
    expect(root.querySelector<HTMLInputElement>('.item-number')!.value).toBe('4');
    root.querySelector<HTMLFormElement>('.item-ask')!.requestSubmit();
    await settle(30);
    expect(texts.slice(-2)).toEqual(['【도 4】', '']);
    // 도(범위지정): 「5-6」 → 둘 다 【도면】 끝에 한 번에.
    (await menu(lineY(1))).find((item) => item.text === '도(범위지정)…')!.action!();
    await settle(10);
    const range = root.querySelector<HTMLFormElement>('.item-range')!;
    expect(range.querySelector<HTMLInputElement>('.item-numbers')!.value).toBe('5-6');
    range.requestSubmit();
    await settle(30);
    expect(last('editor_insert_item')![1]).toEqual(expect.objectContaining({ kind: '도', numbers: ['5', '6'] }));
    expect(texts.slice(-4)).toEqual(['【도 5】', '', '【도 6】', '']);
    // 표준식별항목: 이미 있는 표제(발명의 설명 · 청구범위 · 도면)는 목록에 없다.
    (await menu(lineY(1))).find((item) => item.text === '표준식별항목…')!.action!();
    await settle(10);
    const standard = root.querySelector<HTMLFormElement>('.item-standard')!;
    const options = [...standard.querySelectorAll('option')].map((o) => o.value);
    expect(options).not.toContain('발명의 설명');
    expect(options).not.toContain('청구범위');
    expect(options[0]).toBe('발명의 명칭');
    standard.querySelector('select')!.value = '산업상 이용가능성';
    standard.requestSubmit();
    await settle(30);
    expect(last('editor_insert_standard_heading')).toEqual(['editor_insert_standard_heading', { name: '산업상 이용가능성' }]);
    expect(texts[texts.indexOf('【청구범위】') - 2]).toBe('【산업상 이용가능성】');
  });

  test('paragraph marks: on by default — ↵ at every paragraph end, gone when off, back when on', async () => {
    texts = ['가나다', '', '라마'];
    const root = await open();
    const marks = () => root.querySelectorAll('.nk-pmark').length;
    const pressed = () => root.querySelector('[data-action="marks"]')!.getAttribute('aria-pressed');
    expect(marks()).toBe(3); // 빈 문단도
    expect(pressed()).toBe('true');
    root.querySelector<HTMLButtonElement>('[data-action="marks"]')!.click();
    await settle(10);
    expect(marks()).toBe(0);
    expect(pressed()).toBe('false');
    root.querySelector<HTMLButtonElement>('[data-action="marks"]')!.click();
    await settle(10);
    expect(marks()).toBe(3);
  });

  test('식별항목 삭제 = 통특기 단락삭제 창: 종류 + 번호(쉼표 · 범위) · 표제 위면 채워 둔다 · 청구항은 내용까지', async () => {
    texts = ['가나다', '【도 1】', '', '【청구항 3】', '제1항에 있어서,', '라마', '【청구항 5】', '바사', '【청구항 6】', '아자', '【요약서】'];
    const root = await open();
    const rightClick = (y: number) =>
      root.querySelector('.nk-page')!.dispatchEvent(
        new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 55 * SCALE, clientY: y * SCALE }),
      );
    const removal = () => menus.at(-1)!.find((item) => item.text === '식별항목 삭제')!;
    rightClick(124); // 【도 1】 위 — 도 1 을 채워 둔다
    await settle(10);
    expect(removal().enabled).toBe(true);
    removal().action!();
    await settle(10);
    const form = root.querySelector<HTMLFormElement>('.item-remove')!;
    expect(form.querySelector<HTMLSelectElement>('select')!.value).toBe('도');
    expect(form.querySelector<HTMLInputElement>('.item-numbers')!.value).toBe('1');
    form.querySelector<HTMLSelectElement>('select')!.value = '청구항';
    form.querySelector<HTMLInputElement>('.item-numbers')!.value = '3, 5-6';
    form.requestSubmit();
    await settle(30);
    expect(last('editor_remove_items')).toEqual(['editor_remove_items', { kind: '청구항', numbers: ['3', '5', '6'] }]);
    expect(texts).toEqual(['가나다', '【도 1】', '', '【요약서】']);
  });

  test('a final version shows [0001] to the left of a numbered paragraph only', async () => {
    texts = ['【기술분야】', '가나다', '라마'];
    numbers = [null, '0001', null];
    const root = await open();
    const shown = Array.from(root.querySelectorAll('.nk-pnum')).map((mark) => mark.textContent);
    expect(shown).toEqual(['[0001]']);
  });

  test('shift-arrows select and Cmd+B formats the page selection', async () => {
    vi.mocked(invoke).mockClear();
    const root = await open();
    clickAt(root, 49, 104);
    press(root, 'ArrowRight');
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true, bubbles: true }));
    expect(root.querySelectorAll('.nk-sel')).toHaveLength(1);
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'b', metaKey: true, bubbles: true }));
    await settle(20);
    expect(last('editor_toggle_format')).toEqual([
      'editor_toggle_format',
      { paragraphId: 'paragraph:0', start: 1, end: 2, format: 'bold' },
    ]);
  });

  // ---- 최종 검토 보완 ----

  test('F-1: 구조 창 · 고정 창 · 원문 창에서 눌러 가면 입력 포커스가 숨은 입력 칸으로 돌아온다', async () => {
    texts = ['【발명의 설명】', '가나다. 라마.', '【청구범위】', '【청구항 1】', '장치.'];
    sourceAnswer = xliffSource();
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    const root = await open();
    await settle(10);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    const away = () => {
      const other = document.createElement('button');
      document.body.append(other);
      other.focus();
      expect(document.activeElement).toBe(other);
      other.remove();
    };
    away();
    root.querySelector<HTMLElement>('.tree-label:not(.root)')!.click();
    expect(document.activeElement, '구조 창').toBe(input);
    away();
    root.querySelector<HTMLElement>('.pinned-body p[data-id="paragraph:1"]')!.click();
    expect(document.activeElement, '고정 창').toBe(input);
    q(root, '[data-action="source"]').click();
    await settle(10);
    away();
    sourceSpan(root, 1).click();
    expect(document.activeElement, '원문 창').toBe(input);
    await settle(500);
  });

  test('C: 구조 · 고정 · 원문 창의 mousedown 은 입력 칸 포커스를 빼앗지 않는다 · 조합 중에 이동 뒤처리가 와도 입력 칸 값 · 포커스 그대로', async () => {
    texts = ['【발명의 설명】', '가나다. 라마.', '【청구범위】', '【청구항 1】', '장치.'];
    sourceAnswer = xliffSource();
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    const root = await open();
    await settle(10);
    q(root, '[data-action="source"]').click();
    await settle(10);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    // mousedown 의 기본 동작(포커스 옮기기)을 막아야 포커스가 한 번도 입력 칸을 떠나지 않는다(쪽 · 손잡이와 같게).
    const down = (element: Element) => {
      const event = new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 });
      element.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect(down(root.querySelector('.tree-label:not(.root)')!), '구조 창').toBe(true);
    expect(down(root.querySelector('.pinned-body p[data-id="paragraph:1"]')!), '고정 창').toBe(true);
    expect(down(sourceSpan(root, 1)), '원문 창').toBe(true);
    // 첫 키의 조합이 시작된 뒤 이동(커서 옮기기 · 다시 그리기)이 와도 입력 칸은 그대로 · 조합이 끝나면 새 자리에 들어간다.
    input.focus();
    input.dispatchEvent(new Event('compositionstart'));
    input.value = 'ㅇ';
    root.querySelector<HTMLElement>('.pinned-body p[data-id="paragraph:4"]')!.click();
    await settle(50);
    expect(input.value).toBe('ㅇ');
    expect(document.activeElement).toBe(input);
    input.value = '이';
    input.dispatchEvent(new Event('compositionend'));
    await settle(500);
    expect(last('editor_replace_text')).toEqual(['editor_replace_text', expect.objectContaining({ paragraphId: 'paragraph:4', text: '이장치.' })]);
  });

  test('F-2: 상시 점검 띠는 가운데 열 안쪽에 있다(원문 창 · 툴바 밖) · 열 기준 왼쪽 아래(스타일은 구조 단언 밖 — 보고서에 위치 기술)', async () => {
    const root = await open();
    await settle(10);
    const center = root.querySelector('.editor-center')!;
    expect(center.contains(strip(root))).toBe(true);
    expect(root.querySelector('.editor-source')!.contains(strip(root))).toBe(false);
    expect(root.querySelector('.editor-toolbar')!.contains(strip(root))).toBe(false);
    expect(root.querySelector('.zoom-box')!.contains(strip(root))).toBe(false);
    await settle(500);
  });

  test('F-3: 문서를 닫거나 같은 탭에서 문서가 바뀌면 보정 기준이 처음(연 뒤 고친 것)으로 · 옵션 글도 원래대로', async () => {
    const root = await open();
    const base = root.querySelector<HTMLSelectElement>('.amend-base')!;
    const option = (value: string) => root.querySelector<HTMLOptionElement>(`.amend-base option[value="${value}"]`)!;
    marksAnswer = { paragraphs: [], changed: [], added: [], removed: [] };
    compareAnswer = '1차본.HLT';
    base.value = 'file';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    expect(option('file').textContent).toBe('파일: 1차본.HLT');
    // 닫기.
    q(root, '[data-action="close-document"]').click();
    await settle(20);
    expect(base.value).toBe('');
    expect(option('file').textContent).toBe('다른 파일…');
    // 다시 열어 이전 판을 고른 뒤 같은 탭에서 다른 문서로(이전 판 열기).
    q(root, '[data-action="open"]').click();
    await settle(10);
    historyAnswer = [{ saved: '2026-10-24 13:00:00', size: 4096 }];
    compareHistoryAnswer = '이전 판 — 2026-10-24 11:00:00';
    base.value = 'history';
    base.dispatchEvent(new Event('change'));
    await settle(10);
    root.querySelector<HTMLButtonElement>('.history-shade .history-pick')!.click();
    await settle(10);
    expect(option('history').textContent).toBe('이전 판 — 2026-10-24 11:00:00');
    historyOpened = view(texts);
    q(root, '[data-action="history"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.history-open')!.click();
    await settle(10);
    expect(base.value).toBe('');
    expect(option('history').textContent).toBe('이전 판…');
    await settle(500);
  });

  test('F-4: 같은 탭에서 문서가 바뀌면 옛 문서의 늦은 점검 결과는 그려지지 않는다', async () => {
    liveIssues = [issueOf('error', 'paragraph:0')];
    let release = () => {};
    liveGate = new Promise<void>((resolve) => (release = resolve));
    const root = await open(); // 첫 문서의 점검은 붙들린다
    await settle(10);
    liveIssues = [];
    historyAnswer = [{ saved: '2026-10-24 13:00:00', size: 4096 }];
    historyOpened = view(texts);
    q(root, '[data-action="history"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.history-open')!.click();
    await settle(10);
    expect(strip(root).textContent, '새 문서의 점검').toBe('점검 통과');
    release(); // 옛 문서의 늦은 결과(오류 1건)
    await settle(20);
    expect(strip(root).textContent).toBe('점검 통과');
    expect(root.querySelectorAll('.nk-live')).toHaveLength(0);
    await settle(500);
  });

  test('F-5: 손 고정 · 지우기의 답이 낡은 판이면 그리지 않고 다시 받는다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    clickAt(root, 105, 104);
    const title = () => sourcePane(root).querySelector('.source-title')!.textContent;
    const before = title();
    // 답이 옛 판(99)의 것이다 — 머리 글(손 고정 7)이 바뀌면 안 된다.
    sourceAnswer = withAlignment({ revision: 99, pins: 7 });
    calls.length = 0;
    sourceSpan(root, 0).dispatchEvent(new MouseEvent('click', { bubbles: true, altKey: true }));
    await settle(10);
    expect(last('editor_source_pin')).toBeDefined();
    expect(title()).toBe(before);
    expect(title()).not.toContain('손 고정 7');
    // 다시 받기: 600ms 뒤 정렬 요청.
    await settle(800);
    expect(calls.some(([command]) => command === 'editor_source_align')).toBe(true);
    const mid = title();
    // 지우기도 같다.
    const unpinAll = [...sourcePane(root).querySelectorAll<HTMLButtonElement>('.source-head button')].find((b) => /^(손 고정 지우기|한 번 더)/.test(b.textContent!))!;
    unpinAll.click();
    unpinAll.click();
    await settle(10);
    expect(calls.some(([command]) => command === 'editor_source_unpin_all')).toBe(true);
    expect(title()).toBe(mid);
    await settle(800);
  });

  test('F-6: 손 고정이 실패하면 「[object Object]」가 아니라 까닭을 안내한다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    clickAt(root, 105, 104);
    sourcePinError = { code: 'path_not_allowed', phase: 'editor_closed', details: {} };
    sourceSpan(root, 0).dispatchEvent(new MouseEvent('click', { bubbles: true, altKey: true }));
    await settle(10);
    const status = root.querySelector('.editor-status')!.textContent!;
    expect(status).toContain('손 고정 실패');
    expect(status).not.toContain('[object Object]');
    await settle(500);
  });

  test('F-7: 고친 곳 이동 투어 문구는 고른 기준을 말한다', async () => {
    expect(tourSource).toContain('⌘[ 앞 고친 곳으로 갑니다(고른 기준).');
    expect(tourSource).not.toContain('「연 뒤 고친 것」 기준)');
  });

  test('F-8: 고정 창 높이 손잡이는 눌러도 입력 칸 포커스를 빼앗지 않는다', async () => {
    texts = ['【청구범위】', '가나다'];
    settingsAnswer = { ...SETTINGS, zoom: 1, pinned_on: true };
    liveIssues = [issueOf('error', 'paragraph:1')];
    const root = await open();
    await settle(10);
    clickAt(root, 63, 104);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    input.focus();
    expect(document.activeElement).toBe(input);
    const fire = (target: Element, type: string, Kind: typeof MouseEvent = MouseEvent) => {
      const event = new Kind(type, { bubbles: true, cancelable: true, button: type === 'contextmenu' ? 2 : 0 });
      target.dispatchEvent(event);
      return event;
    };
    const grip = root.querySelector('.pinned-grip')!;
    expect(fire(grip, 'mousedown').defaultPrevented, '손잡이 mousedown').toBe(true);
    expect(fire(grip, 'pointerdown').defaultPrevented, '손잡이 pointerdown').toBe(true);
    expect(document.activeElement).toBe(input);
    await settle(500);
  });

  test('F-11: 아직 보내지 않은 글이 있을 때 도착한 정렬은 적용을 미룬다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    clickAt(root, 60, 104);
    const base = vi.mocked(invoke).getMockImplementation()!;
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    let held = false;
    vi.mocked(invoke).mockImplementation((async (command: string, args?: Record<string, unknown>) => {
      if (command === 'editor_source_align' && !held) {
        held = true;
        calls.push([command, args]);
        await gate;
        return { ...(sourceAnswer as { alignment: object }).alignment, revision: viewRevision };
      }
      return base(command, args as never);
    }) as never);
    type(root, 'X');
    await settle(1100); // 0.4초에 보내고 · 0.6초 뒤 정렬 요청(붙들림)
    expect(held).toBe(true);
    type(root, 'Y'); // 정렬이 오기 전에 새 글(보내지 않음)
    release();
    await settle(20);
    expect(sourcePane(root).querySelector('.current'), '미뤘다 — 아직 안 칠했다').toBeNull();
    await settle(1800); // 보낸 뒤 다시 받아 적용
    expect(sourcePane(root).querySelector('.current')).not.toBeNull();
    vi.mocked(invoke).mockImplementation(base);
    await settle(500);
  });
});

describe('basisDraft', () => {
  test('writes the opinion paragraph: ranges, figures, quotes, the particle after a claim number, and the closing line', () => {
    const hit = (number: string, figures: string[] = []) => ({ number, score: 1, exact: true, quote: `${number} 문장.`, figures });
    const text = basisDraft([
      {
        claim: 1,
        added: false,
        phrases: [
          { text: 'A', hits: [hit('0070', ['9']), hit('0071', ['10']), hit('0072')] },
          { text: 'B', hits: [hit('0015', ['3a']), hit('0070')] },
        ],
      },
      { claim: 4, added: true, phrases: [{ text: 'C', hits: [hit('0020')] }] },
      { claim: 5, added: true, phrases: [{ text: 'D', hits: [] }] },
    ]);
    expect(text.split('\n')).toEqual([
      '청구항 1의 보정 사항(“A”, “B”)은 원출원 명세서의 단락 【0015】, 【0070】~【0072】 및 도 3a, 9~10에 기재된 내용에 근거한 것입니다.',
      '- 【0070】: "0070 문장."',
      '- 【0071】: "0071 문장."',
      '- 【0072】: "0072 문장."',
      '- 【0015】: "0015 문장."',
      '',
      '새로 추가한 청구항 4는 원출원 명세서의 단락 【0020】에 기재된 내용에 근거한 것입니다.',
      '- 【0020】: "0020 문장."',
      '',
      '새로 추가한 청구항 5는 (근거 단락을 고르지 않았습니다 — 직접 쓰세요.)', // 5 = 오 → 는
      '따라서 본 보정은 신규사항 추가에 해당하지 않습니다.',
    ]);
  });
});

describe('goTarget', () => {
  const p = (id: string, text: string, wipo_id: number | null = null, number: string | null = null) => ({ id, text, wipo_id, number });
  test('identification numbers: final numbers first, else wipo_id of a body paragraph (a heading keeps stale ids)', () => {
    const fin = [p('a', '【0049】'), p('b', '본문', 49, '0049'), p('c', '본문', null, '0050')];
    for (const query of ['49', '0049', '【0049】', '[0049]', ' 0049 ']) expect(goTarget(query, fin)).toBe('b');
    expect(goTarget('50', fin)).toBe('c');
    const hlt = [p('h', '【발명의 설명】', 7), p('x', '본문', 7)];
    expect(goTarget('7', hlt)).toBe('x');
    expect(goTarget('8', hlt)).toBeNull();
  });
  test('claims · figures · headings', () => {
    const doc = [p('t', '【기술분야】'), p('c7', '【청구항 7】'), p('c17', '【청구항 17】'), p('f', '【도 3a】')];
    for (const query of ['청구항 7', '청구항7', '제7항', '제 7 항', '7항']) expect(goTarget(query, doc)).toBe('c7');
    expect(goTarget('17항', doc)).toBe('c17');
    expect(goTarget('도 3a', doc)).toBe('f');
    expect(goTarget('도3a', doc)).toBe('f');
    expect(goTarget('기술분야', doc)).toBe('t');
    expect(goTarget('【기술분야】', doc)).toBe('t');
    expect(goTarget('청구항 8', doc)).toBeNull();
    expect(goTarget('', doc)).toBeNull();
  });
});

describe('sectionOf', () => {
  test('big headings switch the section; before the first one is other', () => {
    const ps = ['【발명의 명칭】', '【발명의 설명】', '본문', '【특허청구범위】', '【청구항 1】', '가', '【요약서】', '나', '【청구범위】', '다', '【도면】', '라'].map(
      (text, i) => ({ id: `p${i}`, text }),
    );
    expect([...sectionOf(ps).values()]).toEqual([
      'other', 'description', 'description', 'claims', 'claims', 'claims', 'other', 'other', 'claims', 'claims', 'other', 'other',
    ]);
  });
});

describe('shortenPaths', () => {
  test('경로는 파일 이름만 남기고 상태 글은 그대로', async () => {
    const { shortenPaths } = await import('./text');
    expect(shortenPaths('저장함: /Users/me/긴 폴더 이름/사건/문서 최종본.HLT')).toBe('저장함: 문서 최종본.HLT');
    expect(shortenPaths('보정서(1차) 생성작업을 완료하였습니다. /a/b/x.dta · 최종본 갱신 C:\\Users\\me\\y.fin')).toBe(
      '보정서(1차) 생성작업을 완료하였습니다. x.dta · 최종본 갱신 y.fin',
    );
    expect(shortenPaths('여는 중… (/tmp/a/b.docx)')).toBe('여는 중… (b.docx)');
    expect(shortenPaths('고친 곳 1/3 · 식별번호 / 청구항 / 도면')).toBe('고친 곳 1/3 · 식별번호 / 청구항 / 도면');
  });

  test('상태 줄 · 일괄 띠: 파일 이름만 보이고 전체 경로는 마우스를 올리면', async () => {
    const root = await open();
    await settle(10);
    handlers.get('notice')!({ payload: '제출파일: /Users/me/아주 긴 폴더/사건/최종본.fin' });
    const status = root.querySelector<HTMLElement>('.editor-status')!;
    expect(status.textContent).toBe('제출파일: 최종본.fin');
    expect(status.title).toBe('제출파일: /Users/me/아주 긴 폴더/사건/최종본.fin');
    handlers.get('batch-progress')!({ payload: { at: 0, total: 2, file: 'C:\\긴 폴더\\a.HLT' } });
    expect(root.querySelector('.batch-progress span')!.textContent).toBe('일괄 1/2 · a.HLT');
  });
});

describe('릴리스 노트', () => {
  const RELEASES = [
    { tag_name: 'v0.6.47', body: '## 다음 판\n- 아직' },
    { tag_name: 'v0.6.46', body: '## 새 표제\n\n- 첫째 <b>항목</b>\n- 둘째\n\n맺는 문단' },
    { tag_name: 'v0.6.45', body: '- 상태 알림' },
    { tag_name: 'v0.6.44', body: '- 지난 판' },
    { tag_name: 'v0.6.46-rc', body: '- 시험', prerelease: true },
  ];

  test('지난 판 뒤부터 지금 판까지만, 새 판 먼저 · 글은 이스케이프', async () => {
    const { releaseNotesHtml } = await import('./release-notes');
    const html = releaseNotesHtml(RELEASES, '0.6.44', '0.6.46');
    expect(html).toBe(
      '<h3>서안 0.6.46</h3><h4>새 표제</h4><ul><li>첫째 &lt;b&gt;항목&lt;/b&gt;</li><li>둘째</li></ul><p>맺는 문단</p>' +
        '<h3>서안 0.6.45</h3><ul><li>상태 알림</li></ul>',
    );
    expect(releaseNotesHtml(RELEASES, '0.6.46', '0.6.46')).toBe('');
    expect(releaseNotesHtml(RELEASES, '0.6.9', '0.6.10')).toBe('');
  });

  async function mountWith(updated: unknown, response: () => Promise<Response>) {
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((async (command: string, args?: Record<string, unknown>) =>
      command === 'take_updated_from' ? updated : base(command, args)) as never);
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockImplementation(response as never);
    const root = await open();
    await settle(10);
    const fetched = fetchSpy.mock.calls.length;
    fetchSpy.mockRestore();
    return { root, fetched };
  }

  test('업데이트 뒤 첫 실행이면 창을 띄운다', async () => {
    const { root } = await mountWith({ from: '0.6.44', to: '0.6.46' }, async () => new Response(JSON.stringify(RELEASES)));
    const shade = root.querySelector('.release-notes-shade')!;
    expect(shade.querySelector('header strong')!.textContent).toBe('서안 0.6.46 새 기능');
    expect([...shade.querySelectorAll('h3')].map((h) => h.textContent)).toEqual(['서안 0.6.46', '서안 0.6.45']);
    shade.querySelector<HTMLButtonElement>('.batch-close')!.click();
    expect(root.querySelector('.release-notes-shade')).toBeNull();
  });

  test('새 기능 창이 떠 있으면 키가 뒤 문서로 가지 않고 · Esc 로 닫으면 문서로 돌아간다', async () => {
    const { root } = await mountWith({ from: '0.6.44', to: '0.6.46' }, async () => new Response(JSON.stringify(RELEASES)));
    expect(root.querySelector('.release-notes-shade')!.contains(document.activeElement)).toBe(true);
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(root.querySelector('.release-notes-shade')).toBeNull();
    expect(document.activeElement).toBe(root.querySelector('.caret-input'));
  });

  test('업데이트가 아니거나 노트를 못 받으면 띄우지 않는다', async () => {
    const quiet = await mountWith(null, async () => new Response(JSON.stringify(RELEASES)));
    expect(quiet.root.querySelector('.release-notes-shade')).toBeNull();
    expect(quiet.fetched).toBe(0);
    const offline = await mountWith({ from: '0.6.44', to: '0.6.46' }, async () => {
      throw new TypeError('offline');
    });
    expect(offline.root.querySelector('.release-notes-shade')).toBeNull();
  });
});

describe('단축키 표기 — 윈도', () => {
  test('툴바 · 단축키 모음 · 투어가 Ctrl 로 보인다', async () => {
    const original = Object.getOwnPropertyDescriptor(Navigator.prototype, 'userAgent')!;
    Object.defineProperty(navigator, 'userAgent', { value: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) WebView2', configurable: true });
    try {
      const root = await open();
      expect(root.querySelector('[data-action="save-as"]')!.getAttribute('title')).toBe('다른 이름으로 저장 (Ctrl+Shift+S)');
      expect(root.textContent + [...root.querySelectorAll('[title]')].map((e) => e.getAttribute('title')).join('')).not.toMatch(/[⌘⇧]/);
      handlers.get('menu-action')!({ payload: 'help:shortcuts' });
      await settle(10);
      const table = root.querySelector('.shortcut-shade')!.textContent!;
      expect(table).toContain('Ctrl+Shift+Z');
      expect(table).not.toMatch(/[⌘⇧]/);
      handlers.get('menu-action')!({ payload: 'help:tours' });
      await settle(10);
      const help = root.querySelector('.help-shade')!.textContent!;
      expect(help).toContain('Ctrl+] 다음');
      expect(help).not.toMatch(/[⌘⇧]/);
      root.querySelector<HTMLButtonElement>('.help-tour[data-tour="palette"]')?.click();
      await settle(10);
      const text = root.querySelector('.tour-text')?.textContent ?? '';
      expect(text).toContain('Ctrl+K');
      // 켜 둔 투어는 문서 전체의 ← → 를 가로챈다 — 끄지 않으면 다음 테스트의 화살표를 먹는다.
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      expect(root.querySelector('.tour-text')).toBeNull();
    } finally {
      delete (navigator as unknown as Record<string, unknown>).userAgent;
      Object.defineProperty(Navigator.prototype, 'userAgent', original);
    }
    const mac = await open();
    expect(mac.querySelector('[data-action="save-as"]')!.getAttribute('title')).toBe('다른 이름으로 저장 (⇧⌘S)');
  });
});

describe('파일 끌어다 놓기', () => {
  const drop = (paths: string[]) => drops.at(-1)!({ payload: { type: 'drop', paths, position: { x: 1, y: 1 } } });

  test('고침이 있는 탭에 HLT 를 놓으면 「열기」 단추와 같은 호출 열을 탄다(지금 문서의 고침이 먼저 나간다)', async () => {
    const run = async (act: (root: HTMLElement) => void) => {
      const root = await open();
      clickAt(root, 63, 104);
      type(root, '김');
      calls.length = 0;
      act(root);
      await settle(600);
      return calls.map(([command]) => command === 'editor_open_dropped' ? 'editor_open' : command).filter((command) => ['editor_replace_text', 'editor_open'].includes(command));
    };
    const byButton = await run((root) => q(root, '[data-action="open"]').click());
    const byDrop = await run(() => drop(['/a/명세서.HLT']));
    expect(byButton).toEqual(['editor_replace_text', 'editor_open']);
    expect(byDrop).toEqual(byButton);
    expect(last('editor_open_dropped')).toEqual(['editor_open_dropped', { path: '/a/명세서.HLT' }]);
  });

  test('원문 창 위에 놓은 .pdf · .docx · XLIFF 는 원문으로 걸린다 · 모르는 확장자는 알린다', async () => {
    texts = ['가나다. 라마.', '바사.'];
    sourceAnswer = xliffSource();
    const root = await open();
    q(root, '[data-action="source"]').click();
    await settle(10);
    root.querySelector<HTMLElement>('.editor-source')!.getBoundingClientRect = () => ({ left: 0, right: 100, top: 0, bottom: 100 }) as DOMRect;
    for (const name of ['a.pdf', 'b.docx', 'c.mxliff']) {
      calls.length = 0;
      drop([`/a/${name}`]);
      await settle(30);
      expect(last('editor_source_load')).toEqual(['editor_source_load', { path: `/a/${name}` }]);
    }
    calls.length = 0;
    drop(['/a/메모.txt']);
    await settle(30);
    expect(root.querySelector('.editor-status')!.textContent).toContain('열 수 없는 파일입니다 — 메모.txt');
    expect(calls.filter(([command]) => /source/.test(command))).toEqual([]);
  });

  test('모르는 파일 · 걸 수 없는 원문은 이름을 알리고 백엔드를 부르지 않는다', async () => {
    const root = await open();
    calls.length = 0;
    drop(['/a/메모.txt']);
    await settle(20);
    expect(root.querySelector('.editor-status, [role="status"]')?.textContent ?? root.textContent).toContain('열 수 없는 파일입니다 — 메모.txt');
    expect(calls.filter(([command]) => /dropped|source/.test(command))).toEqual([]);
  });
});

/** 붙들어 둔 명령을 푸는 함수를 함께 준다. */
function hold(command: string): () => void {
  let release = () => {};
  gates.set(command, new Promise<void>((done) => (release = done)));
  return () => {
    gates.delete(command);
    release();
  };
}

describe('처리 중에 친 글', () => {
  // jsdom 에는 없다.
  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => 'blob:x');
    URL.revokeObjectURL = vi.fn();
  });

  const status = (root: HTMLElement) => root.querySelector('.editor-status')!.textContent;
  const errorText = (root: HTMLElement) => root.querySelector('.editor-error')!.textContent;
  const png = (code: number): PlannedImageDto => ({ object_code: code, image: `image:${code}`, x: 100, top: 300, width: 100, height: 50 });

  test('「편집 준비 끝」을 받는 순간 치고 있던 글을 덮지 않는다', async () => {
    viewPreparing = true;
    const root = await open();
    clickAt(root, 86, 106); // 가나다|
    viewPreparing = false; // 2초 뒤 물으면 준비가 끝나 있다
    await settle(1700);
    for (const ch of 'abcdef') {
      type(root, ch);
      await settle(100);
    }
    await settle(500);
    expect(texts[0]).toBe('가나다abcdef');
    expect(status(root)).not.toContain('준비 중');
  });

  test('모두 바꾸는 동안 친 글은 바꾼 뒤에 그 문단에 들어간다', async () => {
    texts = ['가나다', '라마', '가바'];
    const root = await open();
    q(root, '[data-action="find"]').click();
    await settle();
    root.querySelector<HTMLInputElement>('.find-text')!.value = '가';
    root.querySelector<HTMLInputElement>('.replace-text')!.value = '하하';
    const release = hold('editor_replace');
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    clickAt(root, 74, 126); // 라마|
    type(root, '!');
    await settle(10); // 답이 0.4초(글 모으는 동안) 안에 온다
    expect(calls.filter(([name]) => name === 'editor_replace_text')).toHaveLength(0); // 붙들어 둔다
    release();
    await settle(500);
    expect(texts).toEqual(['하하나다', '라마!', '하하바']);
    expect(root.querySelector('.find-count')!.textContent).toBe('2곳 바꿈');
  });

  test('그림 크기를 바꾸는 동안 친 글도 남는다', async () => {
    pageImages = [png(1)];
    const root = await open();
    clickAt(root, 86, 106);
    type(root, 'x'); // 아직 보내지 않았다
    const release = hold('editor_resize_image');
    menus.length = 0;
    const picture = root.querySelector<HTMLImageElement>('.nk-image')!;
    picture.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 0, clientY: 0 }));
    const handle = root.querySelector('.nk-image-handle')!;
    handle.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, clientX: 0, clientY: 0 }));
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 60, clientY: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', {}));
    await settle(10);
    type(root, 'y');
    await settle(10);
    release();
    await settle(500);
    expect(calls.map(([name]) => name).filter((name) => /resize|replace_text/.test(name))).toEqual([
      'editor_replace_text',
      'editor_resize_image',
      'editor_replace_text',
    ]);
    expect(texts[0]).toBe('가나다xy');
  });

  test('배율을 바꿔도 아직 보내지 않은 칸 글이 남는다', async () => {
    cellLines = [{ cell: 'cell:0:0:0', text: '칸글' }];
    settingsAnswer = { autosave_minutes: 2, history_keep: 10, history_days: 30, zoom: 1, marks_default: true, snippets: [], pinned_height: 200, pinned_on: false, live_checks: true };
    const root = await open();
    clickAt(root, 50, 146); // |칸글
    type(root, 'Q');
    handlers.get('settings-changed')!({ payload: { ...(settingsAnswer as object), zoom: 1.3 } });
    await settle(500);
    expect((last('editor_replace_cell_text')![1] as { text: string }).text).toBe('Q칸글');
  });

  test('제출파일: 점검 창이 떠 있는 동안 끝난 한글 조합까지 보낸 뒤 만든다', async () => {
    submitAnswer = [{ kind: 'spacing', code: null, paragraph_id: 'paragraph:0', detail: '공백' }];
    const root = await open();
    clickAt(root, 86, 106);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    q(root, '[data-action="fin"]').click();
    await settle(10);
    input.dispatchEvent(new CompositionEvent('compositionstart'));
    input.value = '한';
    input.dispatchEvent(new CompositionEvent('compositionend'));
    root.querySelector<HTMLFormElement>('.submit-ask')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await settle(60);
    expect(texts[0]).toBe('가나다한');
    const order = calls.map(([name]) => name).filter((name) => /replace_text|export_fin/.test(name));
    expect(order).toEqual(['editor_replace_text', 'editor_export_fin']);
  });

  test('제출파일: 친 글이 거절되면 빠진 채로 만들지 않는다', async () => {
    submitAnswer = [{ kind: 'spacing', code: null, paragraph_id: 'paragraph:0', detail: '공백' }];
    const root = await open();
    clickAt(root, 86, 106);
    q(root, '[data-action="fin"]').click();
    await settle(10);
    type(root, '≈');
    root.querySelector<HTMLFormElement>('.submit-ask')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await settle(60);
    expect(last('editor_export_fin')).toBeUndefined();
    expect(errorText(root)).toContain('≈');
  });

  test('저장은 조합 중이던 글자까지 담는다', async () => {
    const root = await open();
    clickAt(root, 86, 106);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    input.dispatchEvent(new CompositionEvent('compositionstart'));
    input.value = '글';
    // 웹뷰는 포커스가 빠지면 조합을 끝낸다.
    input.addEventListener('blur', () => input.dispatchEvent(new CompositionEvent('compositionend')), { once: true });
    input.focus();
    q(root, '[data-action="save"]').click();
    await settle(60);
    expect(texts[0]).toBe('가나다글');
    expect(calls.map(([name]) => name).filter((name) => /replace_text|editor_save/.test(name))).toEqual(['editor_replace_text', 'editor_save']);
  });

  test('번호 다시 매기기: 미리 보기 뒤 글이 바뀌었으면 옛 글로 덮지 않는다', async () => {
    texts = ['【청구항 1】', '장치.', '【청구항 3】', '제1항의 장치.'];
    renumberAnswer = [{ id: 'paragraph:2', before: '【청구항 3】', after: '【청구항 2】' }];
    const root = await open();
    q(root, '[data-action="tools"]').click();
    await settle(10);
    menus.at(-1)!.find((item) => item.text === '청구항 번호 다시 매기기…')!.action!();
    await settle(10);
    clickAt(root, 50, 146);
    type(root, 'x');
    q(root, '.renumber-apply').click();
    await settle(20);
    expect(last('editor_replace_texts')).toBeUndefined();
    expect(errorText(root)).toContain('미리 보기를 연 뒤 글이 바뀌었습니다');
  });

  test('그림을 바꾸면 같은 번호의 그림을 새로 받고 · 글만 고치면 다시 받지 않는다', async () => {
    pageImages = [png(1)];
    const root = await open();
    const fetched = () => calls.filter(([name]) => name === 'editor_image').length;
    expect(fetched()).toBe(1);
    clickAt(root, 86, 106);
    type(root, 'x');
    await settle(450);
    expect(texts[0]).toBe('가나다x');
    expect(fetched()).toBe(1);
    root.querySelector('.nk-image')!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 0, clientY: 0 }));
    await settle(10);
    menus.at(-1)!.find((item) => item.text === '그림 바꾸기…')!.action!();
    await settle(20);
    expect(fetched()).toBe(2);
  });

  test('그림 하나를 못 읽어도 그 쪽의 글은 보이고 까닭을 알린다', async () => {
    pageImages = [png(1), png(2)];
    failures.set('editor_image', { code: 'structure_invalid', phase: 'image' });
    const root = await open();
    expect(glyphs(root)).toBe('가나다라마');
    expect(errorText(root)).toContain('1쪽 그림 읽기 실패');
  });

  test('모두 바꾸기: 정규식이 틀리면 까닭을 알린다', async () => {
    const root = await open();
    q(root, '[data-action="find"]').click();
    await settle();
    root.querySelector<HTMLInputElement>('.find-text')!.value = '(';
    findError = { code: 'path_not_allowed', phase: 'editor', details: { message: 'unclosed group' } };
    q(root, '[data-action="replace-all"]').click();
    await settle(10);
    expect(root.querySelector('.find-count')!.textContent).toBe('찾을 글 오류: unclosed group');
    expect(last('editor_replace')).toBeUndefined();
  });

  test('되돌리기 · 다시 하기 뒤 커서는 바뀐 자리에 선다(나누기를 되돌려도 옆 문단으로 가지 않는다)', async () => {
    const root = await open();
    clickAt(root, 62, 106); // 가|나다
    press(root, 'Enter');
    await settle(20);
    expect(texts).toEqual(['가', '나다', '라마']);
    vi.mocked(invoke).mockImplementationOnce((async () => {
      texts = ['가나다', '라마'];
      viewRevision += 1;
      return view(texts);
    }) as never);
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true, bubbles: true }));
    await settle(20);
    type(root, 'x');
    await settle(450);
    expect(texts).toEqual(['가x나다', '라마']);
  });

  test('문단을 나누는 동안 누른 자리는 차례가 밀려도 누른 그 글이다', async () => {
    const root = await open();
    clickAt(root, 62, 106);
    const release = hold('editor_replace_text');
    press(root, 'Enter');
    await settle(10);
    clickAt(root, 74, 126); // 라마| — 지금은 둘째 문단, 나눈 뒤엔 셋째
    release();
    await settle(20);
    type(root, 'x');
    await settle(450);
    expect(texts).toEqual(['가', '나다', '라마x']);
  });

  test('정렬 · 들여쓰기는 고른 문단 전부에 한 번에 걸리고 고른 곳이 남는다', async () => {
    texts = ['가나다', '라마', '바사'];
    const root = await open();
    clickAt(root, 62, 106); // 가|나다
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent('mousedown', { bubbles: true, button: 0, shiftKey: true, clientX: 62 * SCALE, clientY: 126 * SCALE }),
    ); // 라|마
    q(root, '[data-action="align-center"]').click();
    await settle(10);
    expect(last('editor_set_alignment')![1]).toEqual({ paragraphIds: ['paragraph:0', 'paragraph:1'], align: 'center' });
    q(root, '[data-action="indent"]').click();
    await settle(10);
    expect(last('editor_shift_indent')![1]).toEqual({ paragraphIds: ['paragraph:0', 'paragraph:1'], step: 800 });
  });

  test('고르며 끌다 쪽 창 끝에 닿으면 화면이 흐르며 이어 고르고 · 떼면 멈춘다', async () => {
    const root = await open();
    const pages = root.querySelector<HTMLElement>('.editor-pages')!;
    pages.getBoundingClientRect = () => ({ top: 0, bottom: 400, left: 0, right: 600, width: 600, height: 400, x: 0, y: 0, toJSON: () => ({}) });
    document.elementFromPoint = () => null;
    clickAt(root, 50, 106);
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 60, clientY: 200, buttons: 1 }));
    await settle(100);
    expect(pages.scrollTop).toBe(0);
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 60, clientY: 430, buttons: 1 }));
    await settle(100);
    const moved = pages.scrollTop;
    expect(moved).toBeGreaterThan(0);
    window.dispatchEvent(new MouseEvent('mouseup', {}));
    await settle(50);
    const stopped = pages.scrollTop;
    await settle(100);
    expect(pages.scrollTop).toBe(stopped);
  });

  test('⇧Enter 는 앞 결과로 · Ctrl+Y 는 다시 하기 · 세 번 누르면 문단 전체', async () => {
    texts = ['가나가', '가라'];
    const root = await open();
    q(root, '[data-action="find"]').click();
    await settle();
    const field = root.querySelector<HTMLInputElement>('.find-text')!;
    field.value = '가';
    const enter = async (shiftKey: boolean) => {
      field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey, bubbles: true }));
      await settle(10);
      return root.querySelector('.find-count')!.textContent!.split(' · ')[0];
    };
    expect([await enter(false), await enter(false), await enter(true), await enter(true)]).toEqual(['1 / 3', '2 / 3', '1 / 3', '3 / 3']);
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'y', ctrlKey: true, bubbles: true }));
    await settle(10);
    expect(last('editor_redo')).toBeDefined();
    const host = root.querySelector('.nk-page')!;
    host.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, detail: 3, clientX: 62 * SCALE, clientY: 106 * SCALE }));
    type(root, '나');
    await settle(450);
    expect(texts).toEqual(['나', '가라']);
  });

  test('자동 저장: 쉬지 않고 쳐도 복구본이 5분 넘게 묵지 않고 · 실패는 한 번만 알린다', async () => {
    const root = await open();
    vi.useFakeTimers();
    try {
      clickAt(root, 86, 106);
      const saves = () => calls.filter(([name]) => name === 'editor_autosave').length;
      for (let minute = 0; minute < 6; minute += 1) {
        type(root, 'x');
        await vi.advanceTimersByTimeAsync(60_000); // 2분을 못 채우고 또 친다
      }
      expect(saves()).toBe(1);
      expect(errorText(root)).toContain('자동 저장(복구본) 실패'); // 가짜 바탕은 이 명령을 모른다
      q(root, '.editor-error').click();
      type(root, 'y');
      await vi.advanceTimersByTimeAsync(AUTOSAVE_MS + 1000);
      expect(saves()).toBeGreaterThan(1);
      expect((root.querySelector('.editor-error') as HTMLElement).hidden).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});

// 한 줄 = 문단 하나, ASCII 한 글자 = 6pt 인 가짜 쪽에서 「몇째 문단 몇째 글자」로 누른다.
describe('처리 중에 이어 한 일은 누른 차례와 그 자리에 걸린다', () => {
  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => 'blob:x');
    URL.revokeObjectURL = vi.fn();
  });
  const stroke = (root: HTMLElement, key: string, held: KeyboardEventInit = {}) =>
    root.querySelector('.caret-input')!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...held }));
  const mouse = (root: HTMLElement, kind: string, line: number, at: number, extra: MouseEventInit = {}) =>
    root.querySelector('.nk-page')!.dispatchEvent(
      new MouseEvent(kind, { bubbles: true, button: 0, buttons: kind === 'mouseup' ? 0 : 1, clientX: (51 + 6 * at) * SCALE, clientY: (105 + 20 * line) * SCALE, ...extra }),
    );
  const tap = (root: HTMLElement, line: number, at: number) => (mouse(root, 'mousedown', line, at), mouse(root, 'mouseup', line, at));
  const drag = (root: HTMLElement, from: [number, number], to: [number, number]) =>
    (mouse(root, 'mousedown', ...from), mouse(root, 'mousemove', ...to), mouse(root, 'mouseup', ...to));
  const sent = (name: string) => calls.filter(([command]) => command === name);
  const errorText = (root: HTMLElement) => root.querySelector('.editor-error')!.textContent;
  /** 가짜 바탕에 없는 명령을 덧댄다. */
  const answer = (extra: (command: string, args: never) => unknown) => {
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((async (command: string, args: never) => {
      const own = extra(command, args);
      return own === undefined ? base(command, args) : (calls.push([command, args]), await own);
    }) as never);
  };

  test.each([
    ['이어 친 글', (root: HTMLElement) => (stroke(root, 'ArrowRight'), type(root, 'XYZ')), 'ABC', ['abcXYZABCdefgh', 'ijkl']],
    ['누른 자리', (root: HTMLElement) => tap(root, 1, 2), 'Q', ['abcdefgh', 'ijQkl']],
    ['고른 곳에 덮어 친 글', (root: HTMLElement) => type(root, 'X'), 'Y', ['XYdefgh', 'ijkl']],
  ])('서식을 거는 동안: %s', async (_, meanwhile, later, expected) => {
    texts = ['abcdefgh', 'ijkl'];
    const root = await open();
    tap(root, 0, 0);
    for (let i = 0; i < 3; i += 1) stroke(root, 'ArrowRight', { shiftKey: true });
    const release = hold('editor_toggle_format');
    stroke(root, 'b', { metaKey: true });
    await settle(10);
    meanwhile(root);
    release();
    await settle(30);
    type(root, later);
    await settle(450);
    expect(texts).toEqual(expected);
  });

  test('모두 바꾸기 뒤 커서는 있던 빈 줄에 남는다(위 · 아래가 함께 바뀌고 빈 줄이 여럿이어도)', async () => {
    texts = ['가a', '', '나', '', '가b'];
    const root = await open();
    tap(root, 3, 0);
    q(root, '[data-action="find"]').click();
    await settle();
    root.querySelector<HTMLInputElement>('.find-text')!.value = '가';
    root.querySelector<HTMLInputElement>('.replace-text')!.value = '하';
    q(root, '[data-action="replace-all"]').click();
    await settle(30);
    type(root, 'Q');
    await settle(450);
    expect(texts).toEqual(['하a', '', '나', 'Q', '하b']);
  });

  test('「고른 곳」 바꾸기는 그 앞뒤를 고친 뒤에도 고른 문단만 바꾼다', async () => {
    texts = ['가나', '', '가 x', '', '가 y', '끝'];
    const root = await open();
    drag(root, [3, 0], [4, 9]);
    q(root, '[data-action="find"]').click();
    await settle();
    const range = root.querySelector<HTMLSelectElement>('.find-range')!;
    range.value = 'span';
    range.dispatchEvent(new Event('change'));
    tap(root, 0, 9);
    press(root, 'Enter'); // 앞에서 문단이 는다
    await settle(20);
    type(root, '새');
    await settle(450);
    tap(root, 6, 9);
    type(root, '!');
    await settle(450);
    expect(texts).toEqual(['가나', '새', '', '가 x', '', '가 y', '끝!']);
    root.querySelector<HTMLInputElement>('.find-text')!.value = '가';
    root.querySelector<HTMLInputElement>('.replace-text')!.value = '하';
    q(root, '[data-action="replace-all"]').click();
    await settle(50);
    expect(texts).toEqual(['가나', '새', '', '가 x', '', '하 y', '끝!']);
  });

  test.each([
    ['fin', 'editor_export_fin'],
    ['amend', 'editor_export_amendment'],
    ['pdf', 'editor_print_pdf'],
    ['docx', 'editor_export_docx'],
    ['close-document', 'editor_close_document'],
  ])('친 글이 거절되면 그 글이 빠진 채 %s 를 이어 하지 않는다', async (action, command) => {
    failures.set('editor_replace_text', { code: 'io_error', phase: 'editor' });
    const root = await open();
    tap(root, 0, 0);
    type(root, 'Z');
    q(root, `[data-action="${action}"]`).disabled = false;
    q(root, `[data-action="${action}"]`).click();
    await settle(60);
    expect([sent('editor_replace_text').length, sent(command).length]).toEqual([1, 0]);
    expect(errorText(root)).toContain('고치기 실패');
  });

  test('창을 닫을 때 친 글이 거절되면 닫지 않고 까닭을 보인다 · 앱 끝내기도 멈춘다', async () => {
    failures.set('editor_replace_text', { code: 'io_error', phase: 'editor' });
    const root = await open();
    tap(root, 0, 0);
    type(root, 'Z');
    void handlers.get('close-requested')!({ payload: 'main' });
    await settle(60);
    expect([sent('editor_close').length, sent('editor_keep_open').length]).toEqual([0, 1]);
    expect(errorText(root)).toContain('고치기 실패');
    void handlers.get('close-requested')!({ payload: 'main' });
    await settle(20);
    expect(sent('editor_close')).toHaveLength(1);
  });

  test('여러 문단을 덮어 치는 첫 글자가 이어 친 글자 뒤로 가지 않는다', async () => {
    texts = ['abcdefgh', 'ijkl'];
    const root = await open();
    tap(root, 0, 0);
    const release = hold('editor_set_alignment');
    q(root, '[data-action="align-center"]').click();
    await settle(10);
    drag(root, [0, 1], [1, 0]);
    for (const digit of '123') type(root, digit);
    release();
    await settle(500);
    expect(texts).toEqual(['a123ijkl']);
  });

  test('문단을 나누는 동안 구조 창에서 누른 절에 친다', async () => {
    texts = ['【발명의 설명】', 'abcdef', '【청구범위】', 'claim'];
    const root = await open();
    tap(root, 1, 3);
    const release = hold('editor_replace_text');
    press(root, 'Enter');
    await settle(10);
    [...root.querySelectorAll<HTMLElement>('.editor-outline *')].filter((node) => node.textContent?.includes('청구범위')).at(-1)!.click();
    type(root, 'NEW');
    release();
    await settle(500);
    expect(texts).toEqual(['【발명의 설명】', 'abc', 'def', '【청구범위】', 'NEWclaim']);
  });

  test('처리 중에 누른 되돌리기 · 서식 · 그림 붙이기는 앞서 친 글과 고른 곳 뒤에 온다', async () => {
    texts = ['abcdef', 'ghi'];
    answer((command) => (command === 'editor_undo' ? ((texts = ['abc', 'def', 'ghi']), (viewRevision += 1), view(texts)) : undefined));
    let root = await open();
    tap(root, 0, 3);
    let release = hold('editor_replace_text');
    press(root, 'Enter');
    await settle(10);
    type(root, 'new');
    stroke(root, 'z', { metaKey: true });
    release();
    await settle(450);
    expect(calls.map(([name]) => name).filter((name) => /undo|replace_text/.test(name))).toEqual(['editor_replace_text', 'editor_replace_text', 'editor_undo']);

    texts = ['abcdef', 'hijkl'];
    root = await open();
    drag(root, [0, 0], [0, 3]);
    release = hold('editor_set_alignment');
    q(root, '[data-action="align-center"]').click();
    await settle(10);
    drag(root, [1, 1], [1, 4]);
    stroke(root, 'b', { metaKey: true });
    release();
    await settle(50);
    expect(last('editor_toggle_format')![1]).toMatchObject({ paragraphId: 'paragraph:1', start: 1, end: 4 });

    texts = ['abcdef', 'ghi'];
    root = await open();
    tap(root, 0, 6);
    release = hold('editor_replace_text');
    press(root, 'Enter');
    await settle(10);
    const paste = new Event('paste', { cancelable: true, bubbles: true });
    Object.assign(paste, { clipboardData: { getData: () => '', files: [new File(['x'], 'a.png', { type: 'image/png' })] } });
    root.querySelector('.caret-input')!.dispatchEvent(paste);
    release();
    await settle(100);
    expect(last('editor_paste_picture')![1]).toMatchObject({ after: 'paragraph:1' });
  });

  test('앞 문단이 거절돼도 그사이 다른 문단에 친 글은 남고 보내진다', async () => {
    texts = ['abc', 'def'];
    const root = await open();
    let reject = (_: unknown) => {};
    let first = true;
    answer((command) => {
      if (command !== 'editor_replace_text' || !first) return undefined;
      first = false;
      return new Promise((_, fail) => (reject = fail));
    });
    tap(root, 0, 3);
    type(root, '1');
    tap(root, 1, 3);
    type(root, 'SECOND');
    await settle(100);
    reject({ code: 'io_error', phase: 'editor' });
    await settle(500);
    expect(texts).toEqual(['abc', 'defSECOND']);
  });

  test('칸 글을 읽는 동안 친 글은 그 칸에 들어간다 · 못 읽으면 앞 문단에 치지 않는다', async () => {
    texts = ['abcdef'];
    cellLines = [{ cell: 'cell:0:0:0', text: 'zz' }];
    const base = vi.mocked(invoke).getMockImplementation()!;
    let readable = true;
    vi.mocked(invoke).mockImplementation((async (command: string, args: never) => {
      if (command === 'editor_cell_text') {
        await settle(100);
        if (!readable) throw { code: 'io_error', phase: 'editor' };
        return 'zz';
      }
      const result = await base(command, args);
      return result && typeof result === 'object' && 'cells' in result ? { ...result, cells: {} } : result; // 모델 준비 전
    }) as never);
    const root = await open();
    tap(root, 0, 1);
    tap(root, 1, 1);
    type(root, 'HELLO');
    await settle(600);
    expect(last('editor_replace_cell_text')![1]).toMatchObject({ text: 'zHELLOz' });
    readable = false;
    tap(root, 0, 1);
    tap(root, 1, 1);
    type(root, 'X');
    await settle(600);
    expect(texts).toEqual(['abcdef']);
    expect(errorText(root)).toContain('칸 읽기');
  });

  test('보정 전후 대비표도 조합 중이던 글자까지 보낸 뒤 만든다', async () => {
    const root = await open();
    tap(root, 0, 0);
    const input = root.querySelector<HTMLTextAreaElement>('.caret-input')!;
    input.dispatchEvent(new CompositionEvent('compositionstart'));
    input.value = '김';
    input.addEventListener('blur', () => input.dispatchEvent(new CompositionEvent('compositionend')), { once: true });
    input.focus();
    handlers.get('menu-action')!({ payload: 'tool:보정 전후 대비표…' });
    await settle(60);
    expect(calls.map(([name]) => name).filter((name) => /replace_text|comparison/.test(name))).toEqual(['editor_replace_text', 'editor_export_comparison_table']);
  });

  const box = (top: number, height: number) => ({ top, bottom: top + height, left: 0, right: 600, width: 600, height, x: 0, y: top, toJSON: () => ({}) });
  test('맨 아랫줄을 누르며 손이 조금 흔들려도 화면이 흐르거나 다음 줄이 골라지지 않는다', async () => {
    texts = Array.from({ length: 20 }, (_, i) => `line${String(i).padStart(2, '0')}xx`);
    const root = await open();
    const pages = root.querySelector<HTMLElement>('.editor-pages')!;
    const host = root.querySelector<HTMLElement>('.nk-page')!;
    pages.getBoundingClientRect = () => box(0, 300);
    host.getBoundingClientRect = () => box(-pages.scrollTop, 842 * SCALE);
    document.elementFromPoint = () => host;
    const point = { clientX: 63 * SCALE, clientY: 294 };
    host.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1, ...point }));
    host.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, buttons: 1, ...point, clientX: point.clientX + 1 }));
    await settle(110);
    host.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, ...point }));
    expect([pages.scrollTop, root.querySelectorAll('.nk-sel').length]).toEqual([0, 0]);
  });

  test('끄는 중에 다른 앱으로 넘어가면 화면이 저절로 흐르지 않는다', async () => {
    const root = await open();
    const pages = root.querySelector<HTMLElement>('.editor-pages')!;
    pages.getBoundingClientRect = () => box(0, 400);
    document.elementFromPoint = () => null;
    mouse(root, 'mousedown', 0, 0);
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 60, clientY: 430, buttons: 1 }));
    await settle(100);
    expect(pages.scrollTop).toBeGreaterThan(0);
    window.dispatchEvent(new Event('blur'));
    const at = pages.scrollTop;
    await settle(150);
    expect(pages.scrollTop).toBe(at);
  });

  test('그림이 든 문단 · 칸에서 그림을 지우면 번호가 밀린 그림을 새로 받는다', async () => {
    const png = (code: number): PlannedImageDto => ({ object_code: code, image: `image:${code}`, x: 100, top: 300, width: 100, height: 50 });
    pageImages = [png(1), png(2)];
    texts = ['_z', 'next'];
    let root = await open();
    let fetched = sent('editor_image').length;
    tap(root, 0, 1);
    const release = hold('editor_replace_text');
    stroke(root, 'Backspace');
    tap(root, 1, 4); // 답이 오기 앞에 다음 문단을 친다
    await settle(20);
    type(root, 'w');
    release();
    await settle(600);
    expect(sent('editor_image').length).toBe(fetched + 2);

    texts = ['abc'];
    cellLines = [{ cell: 'cell:0:0:0', text: '_z' }];
    answer((command, args) => {
      if (command !== 'editor_replace_cell_text') return undefined;
      cellLines = [{ cell: 'cell:0:0:0', text: (args as { text: string }).text }];
      viewRevision += 1;
      return view(texts);
    });
    root = await open();
    fetched = sent('editor_image').length;
    tap(root, 1, 1);
    stroke(root, 'Backspace');
    await settle(500);
    expect(sent('editor_image').length).toBe(fetched + 2);
  });

  test('번호 다시 매기기가 거절되면 까닭을 알린다', async () => {
    failures.set('editor_renumber_preview', { code: 'structure_invalid', phase: 'renumber', details: { reason: 'heading_in_table_tail' } });
    const root = await open();
    await runTool(root, '청구항 번호 다시 매기기…');
    expect(root.querySelector('.renumber-shade')).toBeNull();
    expect(errorText(root)).toContain('청구항 번호 다시 매기기');
  });

  /** 첫 문단 고침은 돌려준 함수를 부를 때 거절되고, 둘째부터는 `slow` ms 뒤에 된다. */
  const rejectFirst = (slow = 0) => {
    let reject = (_: unknown) => {};
    let count = 0;
    answer((command, args) => {
      if (command !== 'editor_replace_text') return undefined;
      count += 1;
      if (count === 1) return new Promise((_, fail) => (reject = fail));
      const { paragraphId, text } = args as { paragraphId: string; text: string };
      return settle(slow).then(() => {
        texts.splice(Number(paragraphId.split(':')[1]), 1, ...text.split('\n'));
        viewRevision += 1;
        return view(texts);
      });
    });
    return () => reject({ code: 'io_error', phase: 'editor' });
  };

  test.each([
    ['제출파일', (root: HTMLElement) => void q(root, '[data-action="fin"]').click(), 'editor_export_fin'],
    ['닫기', () => void handlers.get('close-requested')!({ payload: 'main' }), 'editor_close'],
  ])('앞 문단은 거절되고 뒤 문단은 되었으면 글이 빠진 것이다: %s', async (_, start, done) => {
    texts = ['abc', 'def'];
    const root = await open();
    const reject = rejectFirst();
    tap(root, 0, 3);
    type(root, '1');
    tap(root, 1, 3); // 첫 문단을 보낸다
    type(root, '2');
    start(root);
    await settle(50);
    reject();
    await settle(200);
    expect(texts).toEqual(['abc', 'def2']);
    expect(sent(done)).toHaveLength(0);
  });

  test('앞 문단이 거절되어도 줄 서 있던 뒤 문단 글에 이어 친다', async () => {
    texts = ['abc', 'def'];
    const root = await open();
    const reject = rejectFirst(100);
    tap(root, 0, 3);
    type(root, '1');
    tap(root, 1, 3);
    type(root, 'SECOND');
    await settle(420); // 0.4초 쉬어 둘째도 줄에 섰다
    reject();
    await settle(30);
    type(root, 'X');
    await settle(700);
    expect(texts).toEqual(['abc', 'defSECONDX']);
  });

  test('거절된 글 뒤의 엔터는 되돌린 자리에서 나눈다 — 이어 친 글이 앞 문단에 붙지 않는다', async () => {
    texts = ['abc', 'def'];
    const root = await open();
    tap(root, 0, 3);
    type(root, '≈');
    await settle(5);
    press(root, 'Enter');
    type(root, 'NEXT');
    await settle(600);
    expect(texts).toEqual(['abc', 'NEXT', 'def']);
    expect(errorText(root)).not.toBe('');
  });

  test('나누기와 붙이기로 문단 수가 도로 같아져도 그사이 누른 자리를 찾아간다', async () => {
    texts = ['aaaa', 'b1', 'c2', 'd3', 'e4', 'f5', 'g6'];
    const root = await open();
    tap(root, 0, 2);
    const release = hold('editor_replace_text');
    stroke(root, 'Enter');
    await settle(10);
    tap(root, 6, 0);
    stroke(root, 'Backspace');
    tap(root, 3, 2);
    type(root, 'X');
    release();
    await settle(600);
    expect(texts).toEqual(['aa', 'aa', 'b1', 'c2', 'd3X', 'e4', 'f5g6']);
  });

  test('서식을 거는 동안 새로 고른 곳을 잘라내면 그 글이 잘린다', async () => {
    texts = ['abcdef', 'hijkl'];
    let copied = '';
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text: string) => void (copied = text) } });
    const root = await open();
    drag(root, [0, 0], [0, 3]);
    const release = hold('editor_toggle_format');
    stroke(root, 'b', { metaKey: true });
    await settle(10);
    drag(root, [1, 1], [1, 4]);
    stroke(root, 'x', { metaKey: true });
    stroke(root, 'x', { metaKey: true }); // 거듭 눌러도 한 번
    release();
    await settle(600);
    expect(copied).toBe('ijk');
    expect(texts).toEqual(['abcdef', 'hl']);
  });

  test('점검 창을 접고 문단을 늘린 뒤에도 「가기」가 그 문단으로 간다', async () => {
    texts = ['aaaa', 'bbbb', 'cccc'];
    submitAnswer = [0, 2].map((index) => ({ kind: 'spacing', code: null, paragraph_id: `paragraph:${index}`, detail: `${index}` }));
    const root = await open();
    q(root, '[data-action="fin"]').click();
    await settle(20);
    const go = root.querySelectorAll<HTMLButtonElement>('.submit-go');
    go[0].click();
    tap(root, 0, 2);
    stroke(root, 'Enter');
    await settle(50);
    root.querySelector<HTMLButtonElement>('.review-reopen')!.click();
    go[1].click();
    type(root, 'X');
    await settle(500);
    expect(texts).toEqual(['aa', 'aa', 'bbbb', 'Xcccc']);
  });

  test('점검이 끝나기 전에 거듭 눌러도 한 번만 한다', async () => {
    viewPreparing = true;
    const root = await open();
    let release = hold('editor_submission_checks');
    q(root, '[data-action="fin"]').click();
    await settle(10);
    q(root, '[data-action="fin"]').click();
    await settle(10);
    expect(root.querySelector('.editor-status')!.textContent).toContain('준비가 끝나는 대로');
    release();
    await settle(50);
    expect(sent('editor_export_fin')).toHaveLength(1);

    submitAnswer = [{ kind: 'spacing', code: null, paragraph_id: 'paragraph:0', detail: '공백' }];
    release = hold('editor_submission_checks');
    q(root, '.live-strip').click();
    q(root, '.live-strip').click();
    await settle(10);
    release();
    await settle(50);
    expect(root.querySelectorAll('.submit-ask')).toHaveLength(1);
    // 보기만 하는 창을 둔 채 제출파일을 누르면 새 점검 창으로 바뀐다.
    q(root, '[data-action="fin"]').click();
    await settle(50);
    expect(root.querySelectorAll('.submit-ask')).toHaveLength(1);
    expect(root.querySelector('.submit-ask button[type="submit"]')).not.toBeNull();
  });

  test.each([
    ['format', '.submit-fix-format', 'editor_standardize_format', '줄 간격'],
    ['spacing', '.submit-fix-spaces', 'editor_fix_double_spaces', '공백 두 칸'],
  ])('점검 창의 모두 고치기가 안 되면 고쳤다고 하지 않는다: %s', async (kind, button, command, detail) => {
    submitAnswer = [{ kind, code: null, paragraph_id: 'paragraph:0', detail }];
    const root = await open();
    q(root, '[data-action="fin"]').click();
    await settle(20);
    failures.set(command, { code: 'io_error', phase: 'editor' });
    root.querySelector<HTMLButtonElement>(button)!.click();
    await settle(30);
    const box = root.querySelector('.submit-ask')!;
    expect(box.textContent).not.toContain('고쳤습니다');
    expect(box.querySelectorAll('li')).toHaveLength(1);
    expect(box.querySelector<HTMLButtonElement>(button)!.disabled).toBe(false);
    expect(errorText(root)).not.toBe('');
  });

  test('워드의 줄 바꿈 · PDF 의 쪽 나눔 글자는 문단 나누기로, 제어 글자는 빼고 붙인다', async () => {
    texts = ['abc', 'def'];
    const root = await open();
    tap(root, 0, 3);
    const paste = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(paste, 'clipboardData', { value: { getData: (type: string) => (type === 'text/plain' ? '1\x0b2\n\x0c3\x02\r\n4' : ''), files: [] } });
    root.querySelector('.caret-input')!.dispatchEvent(paste);
    await settle(50);
    expect(texts).toEqual(['abc1', '2', '3', '4', 'def']);
  });
});

describe('창에서 답을 기다리는 동안 문서를 바꾸면', () => {
  test('청구항 인용 점검 창도 닫혀 새 문서로 보정서를 만들지 않는다', async () => {
    issuesAnswer = [{ claim: '2', kind: 'mis_reference', cited: ['3'] }];
    const root = await open();
    q(root, '[data-action="amend"]').click();
    await settle(20);
    expect(root.querySelector('.citation-ask')).not.toBeNull();
    q(root, '[data-action="open"]').click();
    await settle(20);
    expect(root.querySelector('.citation-ask')).toBeNull();
    expect(last('editor_export_amendment')).toBeUndefined();
  });

  test('접어 둔 점검 창은 닫히고 새 문서로 제출파일을 만들지 않는다', async () => {
    submitAnswer = [{ kind: 'spacing', code: null, paragraph_id: 'paragraph:0', detail: '공백' }];
    const root = await open();
    q(root, '[data-action="fin"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.submit-ask .submit-go')!.click(); // 접고 그 자리로
    expect(root.querySelector('.review-reopen')).not.toBeNull();
    q(root, '[data-action="open"]').click();
    await settle(30);
    expect([root.querySelector('.submit-ask'), root.querySelector('.review-reopen')]).toEqual([null, null]);
    expect(last('editor_export_fin')).toBeUndefined();
    expect(root.querySelector('.editor-status')!.textContent).not.toContain('멈췄습니다');
  });

  test('머리말 · 꼬리말을 옮기지 않았다는 알림은 편집 준비 알림이 지우지 않는다', async () => {
    viewPreparing = true;
    const root = await open();
    importNotesAnswer = [{ kind: 'header_footer', count: 1, place: '', message: '머리말 · 꼬리말 1곳은 옮기지 않았습니다' }];
    q(root, '[data-action="import"]').click();
    await settle(10);
    viewPreparing = false;
    await settle(2050);
    const status = root.querySelector('.editor-status')!.textContent;
    expect(status).toContain('편집 준비 끝');
    expect(status).toContain('머리말 · 꼬리말 1곳은 옮기지 않았습니다');
  });

  test('「가기」가 앞머리가 같은 문단 여럿 가운데 첫째로 가면 그렇다고 알린다', async () => {
    const head = '제1항에 있어서, 상기 제어부는 상기 센서로부터 ';
    texts = [`${head}온도 값을 받는 장치.`, `${head}습도 값을 받는 장치.`];
    const root = await open();
    importNotesAnswer = [{ kind: 'footnote', count: 1, place: `「${Array.from(texts[1]).slice(0, 24).join('')}…」 문단`, message: '각주 · 미주 1곳은 옮기지 않았습니다' }];
    q(root, '[data-action="import"]').click();
    await settle(10);
    root.querySelector<HTMLButtonElement>('.import-notes-shade .table-go')!.click();
    expect(root.querySelector('.editor-status')!.textContent).toContain('앞머리가 같은 문단이 2곳');
  });
});
