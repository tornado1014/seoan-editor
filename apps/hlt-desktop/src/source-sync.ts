// 원문 창: 커서가 있는 역문 문장의 원문 문장을 칠하고(문장 짝 → 문장 · 문단 짝 → 점선 문단 · 짝 없음 → 칠하지 않음),
// 원문 문장을 누르면 역문의 짝 문장으로 가고, ⌥-누르기 · 우클릭으로 손 고정을 건다. 오프셋은 모두 UTF-16 코드 단위(Rust 가 바꿔 줬다).
import type { AlignmentDto, NumberMismatchDto, PairDto, PinDto } from './contracts';

type Range = [number, number];

/** `offset` 이 든 문장 번호(문장 끝 바로 뒤 자리는 그 문장 · 다음 문장 시작과 겹치면 다음 문장). 없으면 -1. */
function sentenceAt(ranges: Range[], offset: number): number {
  const inside = ranges.findIndex(([start, end]) => offset >= start && offset < end);
  return inside >= 0 ? inside : ranges.findIndex(([, end]) => offset === end);
}

const numberNote = (m: NumberMismatchDto) =>
  `수가 다릅니다 — ${[m.only_in_target.length ? `번역문에만: ${m.only_in_target.join(', ')}` : '', m.only_in_source.length ? `원문에만: ${m.only_in_source.join(', ')}` : ''].filter(Boolean).join(' · ')}`;
const rangesOf = (a: AlignmentDto, paragraph: string): Range[] => a.target_sentences.find(([id]) => id === paragraph)?.[1] ?? [];

/** 커서 → 짝. 문장 짝이 우선, 없으면 그 문단의 문단 짝, 그것도 없으면 `null`(앞 문단 것을 빌리지 않는다). */
export function pairAtTarget(a: AlignmentDto, paragraph: string, offset: number): PairDto | null {
  const at = sentenceAt(rangesOf(a, paragraph), offset);
  const own = a.pairs.filter((pair) => pair.target_id === paragraph);
  return (
    (at >= 0 ? own.find((pair) => pair.grade === 'sentence' && pair.target_sentence === at) : undefined) ??
    own.find((pair) => pair.grade === 'paragraph') ??
    null
  );
}

/** 원문 문장(문단 번호 · 그 문단 안 오프셋) → 짝. 규칙은 `pairAtTarget` 과 같다. */
export function pairAtSource(a: AlignmentDto, sourceParagraph: number, offset: number): PairDto | null {
  const at = sentenceAt(a.source[sourceParagraph]?.sentences ?? [], offset);
  const own = a.pairs.filter((pair) => pair.source_paragraph === sourceParagraph);
  return (
    (at >= 0 ? own.find((pair) => pair.grade === 'sentence' && pair.source_sentence === at) : undefined) ??
    own.find((pair) => pair.grade === 'paragraph') ??
    null
  );
}

/** 짝의 역문 쪽 범위. 문단 짝은 문단 처음부터 끝까지(`end` = 무한대 — 쪽 줄 길이로 잘린다). */
export function targetRange(a: AlignmentDto, pair: PairDto): { paragraph: string; start: number; end: number } | null {
  if (pair.grade === 'paragraph' || pair.target_sentence === null) {
    return { paragraph: pair.target_id, start: 0, end: Number.POSITIVE_INFINITY };
  }
  const range = rangesOf(a, pair.target_id)[pair.target_sentence];
  return range ? { paragraph: pair.target_id, start: range[0], end: range[1] } : null;
}

const same = (a: PinDto, b: PinDto) =>
  a.target_id === b.target_id &&
  a.target_sentence === b.target_sentence &&
  a.source_paragraph === b.source_paragraph &&
  a.source_sentence === b.source_sentence;

export function createSourceSync(o: {
  pane: HTMLElement;
  /** 원문 문단 mousedown — 입력 칸 포커스를 지키게(기본 동작 막기). */
  keepFocus?(event: MouseEvent): void;
  caret(): { paragraph: string; offset: number } | null;
  go(paragraph: string, offset: number): void;
  markTarget(range: { paragraph: string; start: number; end: number } | null, grade: 'sentence' | 'paragraph'): void;
  pin(pin: PinDto): Promise<AlignmentDto>;
  say(text: string): void;
  /** 실패 안내(`라벨 실패: 까닭` 을 상태줄 · 오류 띠에). 없으면 `say` 로 까닭만. */
  fail?(label: string, error: unknown): void;
  /** 지금 화면 판 번호 — 이와 다른 판의 정렬 결과(손 고정 · 지우기 답)는 낡은 것이라 쓰지 않는다. */
  revision?(): number;
  /** 낡은 결과를 버렸다 — 새 정렬을 다시 받아 달라고. */
  resync?(): void;
  /** 문서 차례의 문단 id — 짝 없는 문단에서 앞쪽 가장 가까운 짝 문단을 찾는 데 쓴다. */
  paragraphs(): string[];
  /** 커서가 지금 화면에 보이는가(보이면 커서가 이기고 `followTop` 은 아무것도 안 한다). */
  caretVisible?(): boolean;
  /** 열 때 · 다시 정렬했을 때 · 손 고정 뒤(머리 글의 수를 다시 그리라고). */
  changed?(a: AlignmentDto): void;
  /** 원문 문장 우클릭 메뉴(없으면 우클릭은 그냥 둔다). */
  menu?(items: { text: string; action(): void }[]): void;
}) {
  let alignment: AlignmentDto | null = null;
  /** 역문 문단 → 그 문단의 첫 짝(정렬을 받을 때 한 번 만든다 — 스크롤 프레임마다 짝 목록을 훑지 않게). */
  let firstPair = new Map<string, PairDto>();
  const indexPairs = (a: AlignmentDto) => {
    firstPair = new Map();
    for (const pair of a.pairs) if (!firstPair.has(pair.target_id)) firstPair.set(pair.target_id, pair);
  };
  let shown = false;
  /** 커서 따라가기(`follow`)와 맨 위 따라가기(`followTop`)의 열쇠는 따로 — 쪽을 다시 그려 불린 `follow` 가 `followTop` 이 옮긴 자리를 되끌지 않게. */
  let caretKey = '';
  let topKey = '';
  /** 고친 뒤 새 정렬이 올 때까지 참 — 옛 범위가 새 글 위에 앉으니 칠하지 않는다. */
  let stale = false;

  function render(a: AlignmentDto) {
    o.pane.replaceChildren(
      ...a.source.map((paragraph, index) => {
        const element = document.createElement('p');
        element.dataset.p = String(index);
        let at = 0;
        paragraph.sentences.forEach(([start, end], sentence) => {
          if (start > at) element.append(paragraph.text.slice(at, start));
          const span = document.createElement('span');
          span.dataset.s = String(sentence);
          span.textContent = paragraph.text.slice(start, end);
          element.append(span);
          at = end;
        });
        if (at < paragraph.text.length) element.append(paragraph.text.slice(at));
        return element;
      }),
    );
    // 수가 다른 짝: 원문 문장(문단 짝이면 문단)에 물결 밑줄 · 올리면 어느 쪽에만 있는 수인지.
    for (const mismatch of a.number_mismatches) {
      const paragraph = o.pane.querySelector<HTMLElement>(`p[data-p="${mismatch.source_paragraph}"]`);
      const element = mismatch.source_sentence === null ? paragraph : paragraph?.querySelector<HTMLElement>(`[data-s="${mismatch.source_sentence}"]`);
      if (!element) continue;
      element.classList.add('number-mismatch');
      element.title = numberNote(mismatch);
    }
  }

  /** 보이는 자리 밖이면 가운데쯤으로(보이면 그대로 — 원문을 누른 사람의 눈을 흔들지 않는다). */
  function reveal(element: HTMLElement) {
    const top = element.offsetTop;
    const view = o.pane.clientHeight;
    if (top < o.pane.scrollTop || top + element.offsetHeight > o.pane.scrollTop + view) {
      o.pane.scrollTop = Math.max(0, top - view / 3);
    }
  }

  function clear() {
    o.pane.querySelector('.current')?.classList.remove('current');
    o.pane.querySelector('.current-para')?.classList.remove('current-para');
  }

  /** 그 문단(짝이 없으면 앞쪽 가장 가까운 짝 문단)의 짝 원문 문단 — 칠하지 않고 보이기만 한다. */
  function earlier(id: string): HTMLElement | null {
    if (!alignment) return null;
    const ids = o.paragraphs();
    for (let at = ids.indexOf(id); at >= 0; at -= 1) {
      const pair = firstPair.get(ids[at]);
      if (pair) return o.pane.querySelector<HTMLElement>(`p[data-p="${pair.source_paragraph}"]`);
    }
    return null;
  }

  /** 고쳤다 — 새 정렬(`update`)이 올 때까지 칠한 것을 거둔다(칸 글은 그대로). */
  function invalidate() {
    stale = true;
    caretKey = '';
    topKey = '';
    clear();
    o.markTarget(null, 'sentence');
  }

  function follow() {
    if (!shown || !alignment || stale) return;
    const caret = o.caret();
    const pair = caret ? pairAtTarget(alignment, caret.paragraph, caret.offset) : null;
    const key = pair ? `${pair.grade}:${pair.source_paragraph}:${pair.source_sentence}` : '';
    const range = pair ? targetRange(alignment, pair) : null;
    o.markTarget(range, pair?.grade ?? 'sentence');
    if (!pair) {
      clear();
      const near = caret ? earlier(caret.paragraph) : null;
      const key = near ? `near:${near.dataset.p}` : '';
      if (near && key !== caretKey) o.pane.scrollTop = near.offsetTop;
      if (key !== caretKey) topKey = ''; // 창이 커서 때문에 움직였으니 맨 위 따라가기도 다시 판단
      caretKey = key;
      return;
    }
    const paragraph = o.pane.querySelector<HTMLElement>(`p[data-p="${pair.source_paragraph}"]`);
    const sentence =
      pair.grade === 'sentence' ? paragraph?.querySelector<HTMLElement>(`[data-s="${pair.source_sentence}"]`) : null;
    const element = sentence ?? paragraph;
    if (!element) return;
    if (!element.classList.contains('current') && !element.classList.contains('current-para')) {
      clear();
      element.classList.add(sentence ? 'current' : 'current-para');
    }
    if (key !== caretKey) reveal(element); // 강조는 위에서 다시 얹었다 — 스크롤만 커서 자리가 바뀌었을 때
    if (key !== caretKey) topKey = '';
    caretKey = key;
  }

  async function pinHere(sentence: HTMLElement | null, paragraphIndex: number) {
    const caret = o.caret();
    const at = caret && alignment ? sentenceAt(rangesOf(alignment, caret.paragraph), caret.offset) : -1;
    if (!caret || at < 0) return o.say('먼저 역문 문장에 커서를 두세요.');
    if (!sentence) return o.say('고정할 원문 문장을 눌러 주세요.');
    const pin = { target_id: caret.paragraph, target_sentence: at, source_paragraph: paragraphIndex, source_sentence: Number(sentence.dataset.s) };
    try {
      const next = await o.pin(pin);
      update(next);
      o.say(next.dropped_pins.some((dropped) => same(dropped, pin)) ? '이 고정은 적용되지 않았습니다(다른 청구항이거나 앞뒤 고정과 차례가 어긋납니다).' : '');
    } catch (error) {
      if (o.fail) o.fail('손 고정', error);
      else o.say(`손 고정 실패: ${error instanceof Error ? error.message : JSON.stringify(error)}`);
    }
  }

  const spot = (event: Event) => {
    const target = event.target as HTMLElement;
    const paragraph = target.closest<HTMLElement>('p[data-p]');
    return { paragraph, sentence: target.closest<HTMLElement>('[data-s]'), index: Number(paragraph?.dataset.p) };
  };
  o.pane.addEventListener('mousedown', (event) => {
    if (alignment && spot(event).paragraph) o.keepFocus?.(event);
  });
  o.pane.addEventListener('click', (event) => {
    if (!alignment) return;
    const { paragraph, sentence, index } = spot(event);
    if (!paragraph) return;
    if ((event as MouseEvent).altKey) return void pinHere(sentence, index);
    const start = sentence ? alignment.source[index].sentences[Number(sentence.dataset.s)][0] : 0;
    const pair = pairAtSource(alignment, index, start);
    const range = pair ? targetRange(alignment, pair) : null;
    if (range) o.go(range.paragraph, range.start);
    else o.say('이 문장은 짝이 없습니다 — ⌥클릭으로 맞출 수 있습니다.');
  });
  o.pane.addEventListener('contextmenu', (event) => {
    const { paragraph, sentence, index } = spot(event);
    if (!o.menu || !paragraph || !sentence) return;
    event.preventDefault();
    o.menu([{ text: '이 문장에 맞추기', action: () => void pinHere(sentence, index) }]);
  });

  function update(a: AlignmentDto) {
    if (o.revision && a.revision !== o.revision()) {
      // 낡은 판의 결과 — 그리지 않고(`stale` 을 거짓으로 만들지 않고) 새 정렬을 다시 받는다.
      invalidate();
      o.resync?.();
      return;
    }
    const scroll = o.pane.scrollTop;
    alignment = a;
    stale = false;
    indexPairs(a);
    render(a);
    o.pane.scrollTop = scroll;
    o.changed?.(a);
    follow();
  }

  return {
    open(a: AlignmentDto) {
      shown = true;
      caretKey = '';
      topKey = '';
      stale = false;
      alignment = a;
      indexPairs(a);
      render(a);
      o.pane.scrollTop = 0;
      o.changed?.(a);
      follow();
    },
    update,
    follow,
    /** 쪽을 스크롤했는데 커서가 안 보일 때: 맨 위 문단의 짝 원문 문단을(없으면 앞쪽 가장 가까운 것을) 칸 맨 위로. 칠하지 않는다. */
    followTop(id: string | null) {
      if (!shown || !id || o.caretVisible?.()) return;
      const near = earlier(id);
      const key = near ? `top:${near.dataset.p}` : '';
      if (near && key !== topKey) o.pane.scrollTop = near.offsetTop;
      topKey = key;
    },
    /** 고쳤다 — 새 정렬(`update`)이 올 때까지 칠한 것을 거둔다(칸 글은 그대로). */
    invalidate,
    close() {
      shown = false;
      stale = false;
      alignment = null;
      firstPair = new Map();
      caretKey = '';
      topKey = '';
      o.pane.replaceChildren();
      o.markTarget(null, 'sentence');
    },
    get shown() {
      return shown;
    },
  };
}
