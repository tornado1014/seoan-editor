// 쪽 위 편집(WYSIWYG)의 커서 셈. 쪽 계획 줄마다 `start`(문단 글 안 자리)와 `stops`(글자 경계 x pt)가 실린다 —
// 클릭 → 자리, 자리 → 그릴 곳, 위아래 이동, 그리고 다시 굽기 전에 보이는 임시 고침(글자를 끼우고 뒤 글자를 민다).
import type { PlannedLineDto, PlannedPageDto } from './contracts';

/** `paragraph` = 본문 문단 id, 또는 표 칸이면 칸 id(`cell:…`) — 칸 줄의 열쇠는 칸이다(`key`). */
export interface Caret {
  paragraph: string;
  offset: number;
}

/** 칸 id 인가(본문 문단 id 는 `paragraph:…`). */
export const isCell = (id: string) => id.startsWith('cell:');

/** 줄의 커서 열쇠: 표 칸 줄은 칸 id, 본문 줄은 문단 id. */
const key = (line: PlannedLineDto) => line.cell ?? line.paragraph;

export interface CaretLine {
  page: number;
  line: PlannedLineDto;
}

/** 커서가 설 수 있는 줄, 쪽 · 위 차례. */
export function caretLines(pages: Map<number, PlannedPageDto>): CaretLine[] {
  const out: CaretLine[] = [];
  for (const index of [...pages.keys()].sort((a, b) => a - b)) {
    for (const line of pages.get(index)!.lines) {
      if (key(line) && line.start !== undefined && line.stops?.length) out.push({ page: index, line });
    }
  }
  return out;
}

const size = (line: PlannedLineDto) => line.stops!.length - 1;

/** 자리가 든 줄. 줄 끝 = 다음 줄 처음이면 다음 줄. */
export function lineAt(lines: CaretLine[], caret: Caret): CaretLine | null {
  let fallback: CaretLine | null = null;
  for (const item of lines) {
    if (key(item.line) !== caret.paragraph) continue;
    const start = item.line.start!;
    if (caret.offset >= start && caret.offset < start + size(item.line)) return item;
    if (caret.offset === start + size(item.line)) fallback = item;
  }
  return fallback;
}

/** 커서를 그릴 곳(쪽 · x · 줄 윗변 pt). */
export function caretPoint(lines: CaretLine[], caret: Caret): { page: number; x: number; top: number } | null {
  const item = lineAt(lines, caret);
  if (!item) return null;
  return { page: item.page, x: item.line.stops![caret.offset - item.line.start!], top: item.line.top };
}

function nearestIndex(line: PlannedLineDto, x: number): number {
  const stops = line.stops!;
  for (let i = 0; i < stops.length - 1; i += 1) {
    if (x < (stops[i] + stops[i + 1]) / 2) return i;
  }
  return stops.length - 1;
}

/** 쪽 위 점(pt) → 자리. 그 쪽의 커서 줄 가운데 세로로 가장 가까운 줄. */
export function hit(lines: CaretLine[], page: number, x: number, y: number): Caret | null {
  let best: CaretLine | null = null;
  let distance = Infinity;
  let across = Infinity;
  for (const item of lines) {
    if (item.page !== page) continue;
    const { top, stops } = item.line;
    const d = y >= top - 3 && y <= top + 15 ? 0 : Math.abs(y - (top + 6));
    // 같은 높이 줄이 여럿(표 한 행의 칸들)이면 가로로 가까운 줄 — 줄 글자 범위 밖으로 떨어진 거리.
    const h = Math.max(0, stops![0] - x, x - stops!.at(-1)!);
    if (d < distance || (d === distance && h < across)) {
      distance = d;
      across = h;
      best = item;
    }
  }
  if (!best) return null;
  return { paragraph: key(best.line)!, offset: best.line.start! + nearestIndex(best.line, x) };
}

/** 위(-1) · 아래(+1) 줄로. `goalX` = 처음 움직이기 시작한 x(짧은 줄을 지나도 열이 유지된다). */
export function vertical(lines: CaretLine[], caret: Caret, direction: -1 | 1, goalX: number): Caret {
  const item = lineAt(lines, caret);
  if (!item) return caret;
  const target = lines[lines.indexOf(item) + direction];
  if (!target) return caret;
  return { paragraph: key(target.line)!, offset: target.line.start! + nearestIndex(target.line, goalX) };
}

/** 줄 처음 · 끝 자리. 끝은 같은 문단 다음 줄이 있으면 그 줄 처음 앞 글자(줄 끝 공백 앞)다. */
export function lineEdge(lines: CaretLine[], caret: Caret, end: boolean): Caret {
  const item = lineAt(lines, caret);
  if (!item) return caret;
  const start = item.line.start!;
  if (!end) return { ...caret, offset: start };
  const next = lines[lines.indexOf(item) + 1];
  const continues = next !== undefined && key(next.line) === caret.paragraph && size(item.line) > 0;
  return { ...caret, offset: start + size(item.line) - (continues ? 1 : 0) };
}

/** 글자 갈래: 공백 · 낱말 글자(한글 · 영문 · 숫자 …) · 그 밖(괄호 · 문장부호 — 「몸체(10)는」이 셋으로 끊긴다). */
const kindOf = (ch: string) => (/\s/.test(ch) ? 0 : /[\p{L}\p{N}\p{M}_]/u.test(ch) ? 1 : 2);

/** 낱말 하나 앞(-1) · 뒤(+1) 자리. 뒤로 갈 때 맥은 낱말 끝, 윈도(`toNext`)는 다음 낱말 처음에 선다. */
export function wordEdge(chars: string[], offset: number, step: -1 | 1, toNext = false): number {
  let at = offset;
  const spaces = () => {
    if (step < 0) while (at > 0 && kindOf(chars[at - 1]) === 0) at -= 1;
    else while (at < chars.length && kindOf(chars[at]) === 0) at += 1;
  };
  const word = () => {
    if (step < 0 ? at <= 0 : at >= chars.length) return;
    const kind = kindOf(chars[step < 0 ? at - 1 : at]);
    if (kind === 0) return;
    if (step < 0) while (at > 0 && kindOf(chars[at - 1]) === kind) at -= 1;
    else while (at < chars.length && kindOf(chars[at]) === kind) at += 1;
  };
  if (step > 0 && toNext) {
    word();
    spaces();
  } else {
    spaces();
    word();
  }
  return at;
}

/** 고른 구간 [a, b)의 칠할 상자들(쪽 · x · 윗변 · 폭 pt). */
export function selectionBoxes(
  lines: CaretLine[],
  paragraph: string,
  a: number,
  b: number,
): { page: number; x: number; top: number; width: number }[] {
  const out = [];
  for (const item of lines) {
    if (key(item.line) !== paragraph) continue;
    const start = item.line.start!;
    const from = Math.max(a, start);
    const to = Math.min(b, start + size(item.line));
    if (from >= to) continue;
    const x = item.line.stops![from - start];
    out.push({ page: item.page, x, top: item.line.top, width: item.line.stops![to - start] - x });
  }
  return out;
}

const width = (ch: string, fontSize: number) => (ch.charCodeAt(0) < 0x80 ? fontSize / 2 : fontSize);
// 탭은 본문 왼쪽 끝(49.80pt)부터 36pt(300 px600) 격자의 다음 칸까지 — 코어 `reflow::next_tab` 과 같다.
const LEFT = 49.8;
const TAB = 36;
const advance = (ch: string, x: number, fontSize: number) =>
  ch === '\t' ? LEFT + (Math.floor((x - LEFT) / TAB + 1e-9) + 1) * TAB - x : width(ch, fontSize);

/**
 * 임시 고침: 자리에 글을 끼운다(줄은 다시 흘리지 않고 뒤 글자를 민다 — 다시 구우면 통특기 줄나눔으로 바로잡힌다).
 * 바뀐 쪽 차례를 돌려준다(없으면 null — 자리를 못 찾았다).
 */
export function previewInsert(pages: Map<number, PlannedPageDto>, caret: Caret, text: string): number | null {
  const lines = caretLines(pages);
  const item = lineAt(lines, caret);
  if (!item) return null;
  const { line } = item;
  const i = caret.offset - line.start!;
  const x0 = line.stops![i];
  const before = line.glyphs.filter((glyph) => glyph.x < x0 - 1e-6).at(-1);
  const fontSize = before?.size ?? line.glyphs[0]?.size ?? 12;
  const chars = Array.from(text);
  const starts: number[] = [];
  let total = 0;
  for (const ch of chars) {
    starts.push(x0 + total);
    total += advance(ch, x0 + total, fontSize);
  }
  for (const glyph of line.glyphs) if (glyph.x >= x0 - 1e-6) glyph.x += total;
  const added = chars
    .map((ch, k) => ({ ch, x: starts[k], size: fontSize, style: before?.style ?? 0, drop: before?.drop ?? 0 }))
    .filter((glyph) => glyph.ch !== ' ' && glyph.ch !== '\t');
  line.glyphs.push(...added);
  line.glyphs.sort((a, b) => a.x - b.x);
  line.stops = [...line.stops!.slice(0, i), ...starts, ...line.stops!.slice(i).map((x) => x + total)];
  for (const other of lines) {
    if (other.line !== line && key(other.line) === caret.paragraph && other.line.start! > line.start!) {
      other.line.start! += chars.length;
    }
  }
  return item.page;
}

/** 임시 고침: 한 줄 안의 [a, b)를 지운다. 줄을 넘는 구간이면 null(다시 굽기를 기다린다). */
export function previewDelete(
  pages: Map<number, PlannedPageDto>,
  paragraph: string,
  a: number,
  b: number,
): number | null {
  const lines = caretLines(pages);
  const item = lineAt(lines, { paragraph, offset: a });
  if (!item) return null;
  const { line } = item;
  const start = line.start!;
  if (a < start || b > start + size(line)) return null;
  const x0 = line.stops![a - start];
  const x1 = line.stops![b - start];
  const shift = x1 - x0;
  line.glyphs = line.glyphs.filter((glyph) => glyph.x < x0 - 1e-6 || glyph.x >= x1 - 1e-6);
  for (const glyph of line.glyphs) if (glyph.x >= x1 - 1e-6) glyph.x -= shift;
  line.stops = [...line.stops!.slice(0, a - start), ...line.stops!.slice(b - start).map((x) => x - shift)];
  for (const other of lines) {
    if (other.line !== line && key(other.line) === paragraph && other.line.start! > start) {
      other.line.start! -= b - a;
    }
  }
  return item.page;
}

type Paragraph = { id: string; text: string };

/** 두 판에서 앞 `head` 개 · 뒤 `tail` 개 문단은 글이 같다 — 그 사이가 바뀐 곳이다. */
export function unchangedEnds(before: Paragraph[], after: Paragraph[]): { head: number; tail: number } {
  const most = Math.min(before.length, after.length);
  let head = 0;
  while (head < most && before[head].text === after[head].text) head += 1;
  let tail = 0;
  while (tail < most - head && before[before.length - 1 - tail].text === after[after.length - 1 - tail].text) tail += 1;
  return { head, tail };
}

const lengthOf = (paragraph: Paragraph) => Array.from(paragraph.text).length;

/** 앞 판의 자리를 바로 뒤 판에서(문단 id 는 차례라, 문단이 늘거나 줄면 같은 id 가 옆 문단이 된다). 바뀐 곳 안이면 같은 글, 없으면
 *  가까운 문단. 여러 판을 건너면 판마다 불러 잇는다 — 늘고 준 것이 섞이면 수가 같아도 사이 문단은 밀려 있다. */
export function carry(before: Paragraph[], after: Paragraph[], at: Caret, ends = unchangedEnds(before, after)): Caret {
  const index = before.findIndex((paragraph) => paragraph.id === at.paragraph);
  if (index < 0 || after.length === 0) return at; // 표 칸
  const { head, tail } = ends;
  let to: Paragraph;
  if (index < head || before.length === after.length) to = after[index];
  else if (index >= before.length - tail) to = after[index + after.length - before.length];
  else {
    // 같은 글이 여럿이면(빈 줄 · 그림 문단) 수가 그대로일 땐 같은 차례의 것, 아니면 있던 자리에 가장 가까운 것.
    const twins = (all: Paragraph[], end: number) => all.slice(head, end).filter(({ text }) => text === before[index].text);
    const old = twins(before, before.length - tail);
    const same = twins(after, after.length - tail);
    const far = (paragraph: Paragraph) => Math.abs(after.indexOf(paragraph) - index);
    const nearest = [...same].sort((a, b) => far(a) - far(b))[0];
    to = (old.length === same.length ? same[old.indexOf(before[index])] : nearest) ?? after[Math.min(index, Math.max(head, after.length - tail - 1), after.length - 1)];
  }
  return { paragraph: to.id, offset: Math.min(at.offset, lengthOf(to)) };
}

/** 두 판 사이에 바뀐 글의 끝(되돌리기 뒤 커서 자리). 글이 안 바뀌었거나 표가 바뀌었으면 null. */
export function changeEnd(before: Paragraph[], after: Paragraph[]): Caret | null {
  const { head, tail } = unchangedEnds(before, after);
  const last = after[after.length - 1 - tail];
  if (after.length - tail <= head) {
    // 문단이 사라지기만 했다 → 그 앞 문단 끝(맨 앞이면 첫 문단 처음).
    if (before.length === after.length || after.length === 0) return null;
    return head > 0 ? { paragraph: after[head - 1].id, offset: lengthOf(after[head - 1]) } : { paragraph: after[0].id, offset: 0 };
  }
  // 표 문단의 글에는 칸 · 줄 끝 표시(제어 문자)가 들어 있다 — 커서는 칸에만 선다.
  if (/[\x12\x13]/.test(last.text)) return null;
  const now = Array.from(last.text);
  const old = Array.from(before.length - tail > head ? before[before.length - 1 - tail].text : '');
  let same = 0;
  while (same < Math.min(now.length, old.length) && now[now.length - 1 - same] === old[old.length - 1 - same]) same += 1;
  return { paragraph: last.id, offset: now.length - same };
}
