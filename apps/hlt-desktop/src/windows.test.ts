import { beforeEach, describe, expect, test, vi } from 'vitest';
import { ask, foldable, hint, openWindow } from './windows';

let root: HTMLElement;
const esc = (init: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true, ...init });
  (document.activeElement ?? document.body).dispatchEvent(event);
  return event;
};
const html = '<div><button type="button" class="batch-close">닫기</button></div>';

beforeEach(() => {
  root = document.createElement('div');
  root.innerHTML = '<textarea class="document"></textarea>';
  document.body.replaceChildren(root);
  root.querySelector('textarea')!.focus();
});

describe('덮는 창', () => {
  test('뜨면 포커스를 창 안으로 옮기고 · 닫기 단추 · Esc 로 닫으면 `closed` 를 한 번만 부른다', () => {
    const closed = vi.fn();
    const { shade, close } = openWindow(root, 'one-shade', html, closed);
    expect(shade.className).toBe('basis-shade one-shade');
    expect(shade.contains(document.activeElement)).toBe(true);
    shade.querySelector<HTMLButtonElement>('.batch-close')!.click();
    expect(shade.isConnected).toBe(false);
    close();
    expect(closed).toHaveBeenCalledTimes(1);
    const again = openWindow(root, 'one-shade', html, closed);
    expect(esc().defaultPrevented).toBe(true);
    expect(again.shade.isConnected).toBe(false);
    expect(closed).toHaveBeenCalledTimes(2);
  });

  test('Esc 는 맨 위 창 하나만 · 조합 중이거나 투어가 떠 있거나 창이 없으면 건드리지 않는다', () => {
    const below = openWindow(root, 'below-shade', html);
    const above = openWindow(root, 'above-shade', html);
    esc({ isComposing: true });
    expect(above.shade.isConnected).toBe(true);
    const tour = document.createElement('div');
    tour.className = 'tour';
    root.append(tour);
    esc();
    expect(above.shade.isConnected).toBe(true);
    tour.remove();
    esc();
    expect([above.shade.isConnected, below.shade.isConnected]).toEqual([false, true]);
    esc();
    expect(below.shade.isConnected).toBe(false);
    expect(esc().defaultPrevented).toBe(false);
  });

  test('같은 이름의 창을 다시 열면 앞 창을 닫고(기다리던 쪽도 풀린다) 새로 띄운다', () => {
    const closed = vi.fn();
    const first = openWindow(root, 'one-shade', html, closed);
    openWindow(root, 'one-shade', html);
    expect(first.shade.isConnected).toBe(false);
    expect(closed).toHaveBeenCalledTimes(1);
    expect(root.querySelectorAll('.one-shade')).toHaveLength(1);
  });

  test('접은 창은 Esc 로 닫히지 않는다 · 띠를 누르면 다시 보이고 그때부터 닫힌다', () => {
    const { shade } = openWindow(root, 'one-shade', html);
    const strip = foldable(root, shade, '다시 열기');
    strip.fold();
    esc();
    expect(shade.isConnected).toBe(true);
    root.querySelector<HTMLButtonElement>('.review-reopen')!.click();
    expect([shade.hidden, root.querySelector('.review-reopen')]).toEqual([false, null]);
    esc();
    expect(shade.isConnected).toBe(false);
  });
});

describe('물음 창', () => {
  const question = {
    className: 'item-ask',
    html: '<input class="field" value="1"><button type="submit">넣기</button><button type="button" class="item-cancel">취소</button><span class="item-hint"></span>',
    cancelled: null,
    focus: '.field',
    submit: (box: HTMLFormElement) => {
      const value = box.querySelector<HTMLInputElement>('.field')!.value;
      if (value) return value;
      hint(box, '비었습니다');
      return undefined;
    },
  };

  test('틀린 값이면 창을 두고 까닭을 알린다 · 맞으면 답을 주고 걷는다', async () => {
    const closed = vi.fn();
    const answer = ask<string | null>(root, { ...question, closed });
    const box = root.querySelector<HTMLFormElement>('.item-ask')!;
    const field = box.querySelector<HTMLInputElement>('.field')!;
    expect([document.activeElement, field.selectionStart, field.selectionEnd]).toEqual([field, 0, 1]);
    field.value = '';
    box.requestSubmit();
    expect([box.isConnected, box.querySelector('.item-hint')!.textContent]).toEqual([true, '비었습니다']);
    field.value = '7';
    box.requestSubmit();
    expect(await answer).toBe('7');
    expect([box.isConnected, closed.mock.calls.length]).toEqual([false, 1]);
  });

  test('취소 단추 · Esc(어느 칸에 있든)는 취소다', async () => {
    const first = ask<string | null>(root, question);
    root.querySelector<HTMLButtonElement>('.item-cancel')!.click();
    expect(await first).toBeNull();
    const second = ask<string | null>(root, question);
    root.querySelector<HTMLTextAreaElement>('.document')!.focus(); // 창 밖(문서)에 커서가 있어도
    esc();
    expect(await second).toBeNull();
  });
});
