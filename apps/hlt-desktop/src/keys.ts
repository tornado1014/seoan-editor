/** 단축키 표기: 글은 맥 표기(⌘ ⇧ ⌥ ⌃)로 쓰고, 윈도에서는 보이기 직전에 Ctrl · Alt · Shift 로 바꾼다.
 *  키 처리는 이미 ⌘ 와 Ctrl 을 같이 받는다(`metaKey || ctrlKey`). 서안은 맥 · 윈도만 낸다 — 윈도가 아니면 맥 표기. */
export const isWindows = (): boolean => typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent);

const NAMES: [string, string][] = [
  ['⌘⌃', 'Ctrl'],
  ['⌥', 'Alt'],
  ['⇧', 'Shift'],
];

export function osKeys(text: string, windows = isWindows()): string {
  if (!windows) return text;
  return text.replace(/[⌘⌃⌥⇧]+/g, (group) =>
    NAMES.filter(([marks]) => [...marks].some((mark) => group.includes(mark)))
      .map(([, name]) => `${name}+`)
      .join(''),
  );
}

/** 커서가 한 번에 움직이는(또는 지우는) 단위. */
export type MoveUnit = 'char' | 'word' | 'line' | 'document';

const MOVES = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown', 'Backspace', 'Delete'];

/** 누른 키 → 커서 움직임 · 지우기(움직임 키가 아니거나 그 조합에 뜻이 없으면 `null`).
 *  맥: ⌥ = 낱말 · ⌘ 좌우 = 줄 · ⌘ 위아래 = 문서. 윈도: Ctrl 좌우 = 낱말 · Ctrl+Home/End = 문서. */
export function caretMove(
  event: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey'>,
  windows = isWindows(),
): { name: string; unit: MoveUnit } | null {
  const { key } = event;
  if (!MOVES.includes(key)) return null;
  const across = ['ArrowLeft', 'ArrowRight', 'Backspace', 'Delete'].includes(key);
  const plain = !event.metaKey && !event.ctrlKey;
  if (windows) {
    if (plain) return { name: key, unit: 'char' };
    if (event.metaKey) return null;
    if (across) return { name: key, unit: 'word' };
    return key === 'Home' || key === 'End' ? { name: key, unit: 'document' } : null;
  }
  if (plain) return { name: key, unit: event.altKey && across ? 'word' : 'char' };
  if (event.ctrlKey) return null;
  if (key === 'ArrowUp' || key === 'ArrowDown') return { name: key, unit: 'document' };
  return across && key !== 'Delete' ? { name: key, unit: 'line' } : null;
}
