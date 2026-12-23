import { describe, expect, test } from 'vitest';
import { caretMove, osKeys } from './keys';

describe('osKeys', () => {
  test('맥은 그대로 · 윈도는 Ctrl · Alt · Shift 차례로', () => {
    expect(osKeys('저장 (⇧⌘S)', false)).toBe('저장 (⇧⌘S)');
    const cases: [string, string][] = [
      ['⇧⌘Z', 'Ctrl+Shift+Z'],
      ['⌘K', 'Ctrl+K'],
      ['⇧Tab', 'Shift+Tab'],
      ['⌘Enter', 'Ctrl+Enter'],
      ['⌘+ · ⌘− · ⌘0', 'Ctrl++ · Ctrl+− · Ctrl+0'],
      ['설정 (⌘,)', '설정 (Ctrl+,)'],
      ['⌥⇧⌘X', 'Ctrl+Alt+Shift+X'],
    ];
    for (const [mac, windows] of cases) expect(osKeys(mac, true)).toBe(windows);
  });
});

describe('caretMove', () => {
  const press = (key: string, held: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey', boolean>> = {}) =>
    ({ key, metaKey: false, ctrlKey: false, altKey: false, ...held });
  const unit = (event: ReturnType<typeof press>, windows: boolean) => caretMove(event, windows)?.unit ?? null;

  test('맥: ⌥ 낱말 · ⌘ 줄 · 문서', () => {
    expect(unit(press('ArrowLeft'), false)).toBe('char');
    expect(unit(press('ArrowLeft', { altKey: true }), false)).toBe('word');
    expect(unit(press('Backspace', { altKey: true }), false)).toBe('word');
    expect(unit(press('ArrowRight', { metaKey: true }), false)).toBe('line');
    expect(unit(press('Backspace', { metaKey: true }), false)).toBe('line');
    expect(unit(press('ArrowDown', { metaKey: true }), false)).toBe('document');
    expect(unit(press('ArrowLeft', { ctrlKey: true }), false)).toBeNull(); // 데스크톱 넘기기
    expect(unit(press('Home'), false)).toBe('char');
  });

  test('윈도: Ctrl 낱말 · Ctrl+Home/End 문서', () => {
    expect(unit(press('ArrowRight', { ctrlKey: true }), true)).toBe('word');
    expect(unit(press('Delete', { ctrlKey: true }), true)).toBe('word');
    expect(unit(press('End', { ctrlKey: true }), true)).toBe('document');
    expect(unit(press('ArrowDown', { ctrlKey: true }), true)).toBeNull();
    expect(unit(press('PageDown'), true)).toBe('char');
  });

  test('움직임 키가 아니면 null', () => {
    expect(caretMove(press('a'), false)).toBeNull();
    expect(caretMove(press('Enter', { metaKey: true }), false)).toBeNull();
  });
});
