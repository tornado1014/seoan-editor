// 편집기 위에 뜨는 창의 공통 뼈대: 덮는 창(`openWindow`) · 물음 창(`ask`) · 접었다 다시 열기(`foldable`).
// Esc 는 맨 위에 보이는 창 하나만 닫는다. 창이 뜨면 포커스도 창 안으로 옮긴다 — 뒤에 있는 문서에 글이 들어가지 않게.

interface Layer {
  element: HTMLElement;
  close: () => void;
}

/** 떠 있는 창(나중에 뜬 것이 뒤). */
let layers: Layer[] = [];

function onKey(event: KeyboardEvent) {
  // 조합 중 Esc 는 조합을 지우는 키다 · 투어가 떠 있으면 투어가 받는다.
  if (event.key !== 'Escape' || event.isComposing || document.querySelector('.tour')) return;
  const top = layers.filter(({ element }) => element.isConnected && !element.hidden).at(-1);
  if (!top) return;
  event.preventDefault();
  event.stopPropagation();
  top.close();
}

/** 창 하나를 얹는다. 돌려주는 함수는 창을 걷는다(여러 번 불러도 처음 한 번만 — 그때 참). */
function mount(root: HTMLElement, element: HTMLElement, close: () => void): () => boolean {
  document.addEventListener('keydown', onKey, true); // 같은 함수라 여러 번 걸어도 한 번이다.
  layers = [...layers.filter((layer) => layer.element.isConnected), { element, close }];
  root.append(element);
  return () => {
    if (!layers.some((layer) => layer.element === element)) return false;
    layers = layers.filter((layer) => layer.element !== element);
    element.remove();
    return true;
  };
}

/** 떠 있는 창을 이름으로 닫는다(취소한 셈 · 접어 둔 것도). */
export function closeWindow(className: string) {
  layers.find(({ element }) => element.isConnected && element.classList.contains(className))?.close();
}

/**
 * 화면을 덮는 창. `.batch-close` 단추 · Esc · 돌려주는 `close` 가 창을 닫고 `closed` 를 한 번 부른다.
 * 같은 이름의 창이 떠 있으면 먼저 닫는다.
 */
export function openWindow(
  root: HTMLElement,
  className: string,
  html: string,
  closed?: () => void,
): { shade: HTMLDivElement; close: () => void } {
  closeWindow(className);
  const shade = document.createElement('div');
  shade.className = `basis-shade ${className}`;
  shade.innerHTML = html;
  const close = () => {
    if (unmount()) closed?.();
  };
  const unmount = mount(root, shade, close);
  const button = shade.querySelector<HTMLButtonElement>('.batch-close');
  button?.addEventListener('click', close);
  button?.focus();
  return { shade, close };
}

export interface Question<T> {
  className: string;
  html: string;
  /** 취소 · Esc 의 답. */
  cancelled: T;
  /** 보내기(Enter · 확인 단추)의 답. `undefined` 면 창을 둔다(틀린 값 — 까닭은 `hint` 로 알린다). */
  submit: (box: HTMLFormElement) => T | undefined | Promise<T | undefined>;
  /** 창 안 단추 · 칸 배선(그 자리에서 답하려면 `done`). */
  wire?: (box: HTMLFormElement, done: (answer: T) => void) => void;
  /** 처음 포커스를 둘 칸 · 단추. */
  focus?: string;
  /** 답한 뒤(취소 포함) 창을 걷고 바로. */
  closed?: () => void;
}

/** 물음 창: 폼 하나를 띄우고 답을 한 번 돌려준다. `.item-cancel` 단추와 Esc 는 취소다. */
export function ask<T>(root: HTMLElement, question: Question<T>): Promise<T> {
  return new Promise((resolve) => {
    const box = document.createElement('form');
    box.className = question.className;
    box.innerHTML = question.html;
    const done = (answer: T) => {
      if (!unmount()) return;
      question.closed?.();
      resolve(answer);
    };
    const cancel = () => done(question.cancelled);
    box.addEventListener('submit', async (event) => {
      event.preventDefault();
      const answer = question.submit(box);
      const value = answer instanceof Promise ? await answer : answer;
      if (value !== undefined) done(value);
    });
    box.querySelector('.item-cancel')?.addEventListener('click', cancel);
    question.wire?.(box, done);
    const unmount = mount(root, box, cancel);
    const first = question.focus ? box.querySelector<HTMLElement>(question.focus) : null;
    first?.focus();
    if (first instanceof HTMLInputElement && (first.type === 'text' || first.type === 'number')) first.select();
  });
}

/** 물음 창 아래 한 줄 도움말을 바꾼다(틀린 값을 알릴 때). */
export function hint(box: HTMLElement, text: string) {
  box.querySelector('.item-hint')!.textContent = text;
}

/** 그 문서에 매인 창 = 문서를 보며 답하는 창(점검 · 청구항 인용 · 보정안 · 보정 근거 · 옮기지 못한 것). */
const bound = new WeakSet<HTMLElement>();
export const bindToDocument = (element: HTMLElement) => void bound.add(element);

/** 문서에 매인 창을 접은 것까지 모두 닫는다(취소한 셈). 다른 문서를 보이기 앞에 부른다 — 남겨 두면 앞 문서의 답을 새 문서에 건다. */
export function closeBound() {
  for (const layer of [...layers]) if (bound.has(layer.element)) layer.close();
}

/** 창을 접고 「다시 열기」 띠를 단다 — 띠를 누르면 고른 것 · 고쳐 쓴 글 그대로 다시 보인다. `drop` = 띠를 치운다. */
export function foldable(root: HTMLElement, element: HTMLElement, label: string): { fold: () => void; drop: () => void } {
  bindToDocument(element);
  const strip = document.createElement('button');
  strip.type = 'button';
  strip.className = 'review-reopen';
  strip.textContent = label;
  strip.addEventListener('click', () => {
    strip.remove();
    element.hidden = false;
  });
  return {
    fold: () => {
      element.hidden = true;
      root.append(strip);
    },
    drop: () => strip.remove(),
  };
}
