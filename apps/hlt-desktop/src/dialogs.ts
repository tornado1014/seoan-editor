// 편집기의 물음 창: 묻고 답만 돌려준다(문서를 고치는 일은 부른 쪽이 한다).
import {
  editorCp949Scan,
  type AmendmentStateDto,
  type Cp949FindingDto,
  type FinAmendmentStatusDto,
  type SpecKindDto,
  type SpecOptionsDto,
} from './contracts';
import { escapeHtml, ITEM_KINDS, parseNumbers } from './text';
import { ask, hint } from './windows';

const value = (box: HTMLElement, selector: string) => box.querySelector<HTMLInputElement | HTMLSelectElement>(selector)!.value;

/** 식별항목 번호 묻기(작은 입력 칸 · Enter = 넣기 · Esc = 취소). 영문 · 숫자만. */
export function askNumber(root: HTMLElement, kind: string, suggested: string): Promise<string | null> {
  return ask<string | null>(root, {
    className: 'item-ask',
    html: `<label>【${kind} <input class="item-number" value="${escapeHtml(suggested)}" size="6" autocomplete="off" spellcheck="false">】</label>
      <button type="submit">넣기</button><button type="button" class="item-cancel">취소</button><span class="item-hint">영문 · 숫자</span>`,
    cancelled: null,
    focus: '.item-number',
    submit: (box) => {
      const number = value(box, '.item-number');
      if (/^[A-Za-z0-9]+$/.test(number)) return number;
      hint(box, '번호는 영문과 숫자만 됩니다');
      return undefined;
    },
  });
}

/** 도(범위지정): 「2-4」 · 「5, 7」 → 번호 목록. */
export function askFigureRange(root: HTMLElement, suggested: string): Promise<string[] | null> {
  return ask<string[] | null>(root, {
    className: 'item-ask item-range',
    html: `<label>【도 <input class="item-numbers" value="${escapeHtml(suggested)}" size="10" autocomplete="off" spellcheck="false">】</label>
      <button type="submit">추가</button><button type="button" class="item-cancel">취소</button><span class="item-hint">예: 2-4, 7</span>`,
    cancelled: null,
    focus: '.item-numbers',
    submit: (box) => {
      const numbers = parseNumbers(value(box, '.item-numbers'));
      if (numbers) return numbers;
      hint(box, '번호는 「2-4, 7」처럼 적습니다');
      return undefined;
    },
  });
}

/** 단락삭제 창(통특기와 같은 꼴): 삭제 대상 종류 · 삭제 번호(「3, 5-7」). */
export function askRemoval(
  root: HTMLElement,
  kind: string,
  number: string,
): Promise<{ kind: string; numbers: string[] } | null> {
  return ask<{ kind: string; numbers: string[] } | null>(root, {
    className: 'item-ask item-remove',
    html: `<label>삭제 대상 <select>${ITEM_KINDS.map((k) => `<option value="${k}"${k === kind ? ' selected' : ''}>【${k} 】</option>`).join('')}</select></label>
      <label>삭제 번호 <input class="item-numbers" value="${escapeHtml(number)}" size="10" autocomplete="off" spellcheck="false"></label>
      <button type="submit">단락삭제 실행</button><button type="button" class="item-cancel">취소</button><span class="item-hint">예: 3, 5-7</span>`,
    cancelled: null,
    focus: '.item-numbers',
    submit: (box) => {
      const numbers = parseNumbers(value(box, '.item-numbers'));
      if (numbers) return { kind: value(box, 'select'), numbers };
      hint(box, '번호는 「3, 5-7」처럼 적습니다');
      return undefined;
    },
  });
}

/** 표준식별항목 고르기(문서에 아직 없는 표제들). */
export function askStandardHeading(root: HTMLElement, names: string[]): Promise<string | null> {
  return ask<string | null>(root, {
    className: 'item-ask item-standard',
    html: `<label>표준식별항목 <select>${names.map((name) => `<option value="${name}">【${name}】</option>`).join('')}</select></label>
      <button type="submit">넣기</button><button type="button" class="item-cancel">취소</button><span class="item-hint">작성지침 차례 자리에 넣습니다</span>`,
    cancelled: null,
    focus: 'select',
    submit: (box) => value(box, 'select'),
  });
}

/** 새 명세서 창(통특기 새문서와 같은 선택사항): 실용신안은 도면이 늘 있고 · PCT 는 제출유예가 없다. 취소면 null. */
export function askSpecification(root: HTMLElement): Promise<{ kind: SpecKindDto; options: SpecOptionsDto } | null> {
  return ask<{ kind: SpecKindDto; options: SpecOptionsDto } | null>(root, {
    className: 'item-ask spec-ask',
    html: `<label>종류 <select class="spec-kind">
        <option value="patent">특허명세서</option><option value="utility">실용신안명세서</option><option value="pct">PCT특허 국내진입명세서</option>
      </select></label>
      <label><input type="checkbox" class="spec-drawings" checked> 도면 포함</label>
      <label><input type="checkbox" class="spec-deferred"> 특허청구범위 제출유예</label>
      <label><input type="checkbox" class="spec-industrial"> 산업상 이용 가능성</label>
      <button type="submit">만들기</button><button type="button" class="item-cancel">취소</button>`,
    cancelled: null,
    focus: '.spec-kind',
    wire: (box) => {
      const kind = box.querySelector<HTMLSelectElement>('.spec-kind')!;
      const drawings = box.querySelector<HTMLInputElement>('.spec-drawings')!;
      const deferred = box.querySelector<HTMLInputElement>('.spec-deferred')!;
      kind.addEventListener('change', () => {
        drawings.disabled = kind.value === 'utility';
        if (drawings.disabled) drawings.checked = true;
        deferred.disabled = kind.value === 'pct';
        if (deferred.disabled) deferred.checked = false;
      });
    },
    submit: (box) => {
      const on = (name: string) => box.querySelector<HTMLInputElement>(`.spec-${name}`)!.checked;
      return {
        kind: value(box, '.spec-kind') as SpecKindDto,
        options: { drawings: on('drawings'), deferred: on('deferred'), industrial: on('industrial') },
      };
    },
  });
}

/** 표 크기: 줄 1–200 · 칸 1–40. */
export function askTableSize(root: HTMLElement): Promise<{ rows: number; columns: number } | null> {
  return ask<{ rows: number; columns: number } | null>(root, {
    className: 'item-ask',
    html: `<label>줄 <input class="table-rows" type="number" min="1" max="200" value="2" size="4"></label>
      <label>칸 <input class="table-columns" type="number" min="1" max="40" value="2" size="4"></label>
      <button type="submit">표 넣기</button><button type="button" class="item-cancel">취소</button><span class="item-hint">줄 1–200 · 칸 1–40</span>`,
    cancelled: null,
    focus: '.table-rows',
    submit: (box) => {
      const rows = Number(value(box, '.table-rows'));
      const columns = Number(value(box, '.table-columns'));
      const within = (count: number, most: number) => Number.isInteger(count) && count >= 1 && count <= most;
      if (within(rows, 200) && within(columns, 40)) return { rows, columns };
      hint(box, '줄은 1–200, 칸은 1–40 사이 정수');
      return undefined;
    },
  });
}

/** 그림 크기를 mm 로(비율 고정 — 한 칸을 고치면 다른 칸이 따라온다) → 지금 크기에 곱할 배율. */
export function askPictureScale(root: HTMLElement, width: number, height: number, closed: () => void): Promise<number | null> {
  return ask<number | null>(root, {
    className: 'item-ask',
    html: `<label>가로 <input class="picture-width" size="6" autocomplete="off" value="${width.toFixed(1)}"> mm</label>
      <label>× 세로 <input class="picture-height" size="6" autocomplete="off" value="${height.toFixed(1)}"> mm</label>
      <button type="submit">바꾸기</button><button type="button" class="item-cancel">취소</button>
      <span class="item-hint">비율 고정 · 본문 174 × 240mm, 표 칸은 칸 폭보다 커지지 않습니다</span>`,
    cancelled: null,
    focus: '.picture-width',
    closed,
    wire: (box) => {
      const across = box.querySelector<HTMLInputElement>('.picture-width')!;
      const down = box.querySelector<HTMLInputElement>('.picture-height')!;
      const follow = (from: HTMLInputElement, to: HTMLInputElement, ratio: number) =>
        from.addEventListener('input', () => {
          const typed = parseFloat(from.value);
          if (typed > 0) to.value = (typed * ratio).toFixed(1);
        });
      follow(across, down, height / width);
      follow(down, across, width / height);
    },
    submit: (box) => {
      const typed = parseFloat(value(box, '.picture-width'));
      if (typed > 0) return typed / width;
      hint(box, '0 보다 큰 숫자를 넣어 주세요');
      return undefined;
    },
  });
}

/** ⌘G 가기: 친 글을 `find` 로 찾는다(못 찾으면 창을 두고 다시 치게). */
export function askGo(
  root: HTMLElement,
  find: (text: string) => string | null,
  closed: () => void,
): Promise<{ id: string; text: string } | null> {
  return ask<{ id: string; text: string } | null>(root, {
    className: 'item-ask go-ask',
    html: `<label>가기 <input class="go-text" size="14" autocomplete="off" spellcheck="false"></label>
      <button type="submit">가기</button><span class="item-hint">0049 · 청구항 7 · 도 3 · 기술분야</span>`,
    cancelled: null,
    focus: '.go-text',
    closed,
    submit: (box) => {
      const field = box.querySelector<HTMLInputElement>('.go-text')!;
      const text = field.value.trim();
      const id = find(field.value);
      if (id) return { id, text };
      hint(box, `「${text}」이(가) 없습니다`);
      field.select();
      return undefined;
    },
  });
}

/** CP949 밖 글자 확인 표: 줄 = 글자 한 종류(코드 · 몇 곳 · 처음 나온 곳 앞뒤 글 · 바꿀 글자 칸 · 지움).
 *  돌려줌 = 고른 대응(글자 → 바꿀 글 · 빈 글 = 지움) · 취소면 `null`. 바꿀 글도 CP949 인지 확인한 뒤에 닫는다. */
export function reviewCp949(
  root: HTMLElement,
  findings: Cp949FindingDto[],
  what: string,
): Promise<Record<string, string> | null> {
  const rows = findings
    .map((item, i) => {
      const from = escapeHtml(item.from);
      const context = escapeHtml(item.context).split(from).join(`<mark>${from}</mark>`);
      const none = item.suggestion === null;
      return `<tr class="${none ? 'cp949-none' : ''}"><td class="cp949-char">${from}</td><td>${item.code}</td><td>${item.count}곳</td>
        <td class="cp949-context">${context}</td>
        <td><input data-row="${i}" value="${escapeHtml(item.suggestion ?? '')}" placeholder="${none ? '대응 없음 — 입력' : ''}" size="9" autocomplete="off" spellcheck="false"></td>
        <td><input type="checkbox" data-drop="${i}"></td></tr>`;
    })
    .join('');
  return ask<Record<string, string> | null>(root, {
    className: 'cp949-review',
    html: `<header>${escapeHtml(what)} — HLT(CP949)에 쓸 수 없는 글자</header>
      <p class="cp949-hint">바꿀 글자를 확인하거나 고치세요. 대응이 없는 글자(붉은 줄)는 직접 넣거나 「지움」을 고르세요.</p>
      <div class="cp949-table"><table><thead><tr><th>글자</th><th>코드</th><th>횟수</th><th>앞뒤 글</th><th>바꿀 글자</th><th>지움</th></tr></thead><tbody>${rows}</tbody></table></div>
      <p class="cp949-error" aria-live="polite"></p>
      <div class="cp949-buttons"><button type="submit">바꾸기</button><button type="button" class="item-cancel cp949-cancel">취소</button></div>`,
    cancelled: null,
    focus: '[data-row]',
    submit: async (box) => {
      const error = box.querySelector<HTMLParagraphElement>('.cp949-error')!;
      const choices: Record<string, string> = {};
      for (const [i, item] of findings.entries()) {
        const drop = box.querySelector<HTMLInputElement>(`[data-drop="${i}"]`)!.checked;
        const to = drop ? '' : value(box, `[data-row="${i}"]`);
        if (!to && !drop) {
          error.textContent = `${item.from} (${item.code}): 바꿀 글자를 넣거나 「지움」을 고르세요.`;
          return undefined;
        }
        choices[item.from] = to;
      }
      const still = await editorCp949Scan(Object.values(choices).join(''));
      if (still.length === 0) return choices;
      error.textContent = `바꿀 글자에도 쓸 수 없는 글자가 있습니다: ${still.map((item) => `${item.from} (${item.code})`).join(', ')}`;
      return undefined;
    },
  });
}

/** 보정서 상태(통특기 최종본 불러오기 「상태 변경」): 보정서마다 제출 · 제외 · 삭제 → 바뀐 것만 돌려준다(취소면 빈 목록). */
export function askAmendmentStates(
  root: HTMLElement,
  list: FinAmendmentStatusDto[],
  closed: () => void,
): Promise<[string, AmendmentStateDto][]> {
  const option = (state: AmendmentStateDto, label: string, selected: boolean) =>
    `<option value="${state}"${selected ? ' selected' : ''}>${label}</option>`;
  const chosen = (box: HTMLElement) =>
    [...box.querySelectorAll<HTMLSelectElement>('select')].map(
      (select) => [list[Number(select.dataset.index)], select.value as AmendmentStateDto] as const,
    );
  return ask<[string, AmendmentStateDto][]>(root, {
    className: 'item-ask amend-states',
    html: `<strong>보정서 상태 — ${list.length}건</strong>
      <p>다시 만들 보정서는 앞서 만든 것을 「제외」나 「삭제」로 바꾼 뒤 만드세요.</p>
      <table><thead><tr><th>보정서</th><th>날짜</th><th>상태</th></tr></thead><tbody>${list
        .map(
          (item, index) => `<tr><td>${escapeHtml(item.name)}</td><td>${escapeHtml(item.date)}</td><td><select data-index="${index}">${option('submitted', '제출', item.submitted)}${option('excluded', '제외', !item.submitted)}${option('deleted', '삭제', false)}</select></td></tr>`,
        )
        .join('')}</tbody></table>
      <p class="amend-states-warning" aria-live="polite"></p>
      <button type="submit">바꾸기</button><button type="button" class="item-cancel">취소</button>`,
    cancelled: [],
    focus: 'select',
    closed,
    wire: (box) => {
      const warn = () => {
        const states = chosen(box);
        const notes: string[] = [];
        if (states.some(([item, state]) => item.submitted && state === 'excluded'))
          notes.push('이미 제출한 보정서를 제외하고 보정서를 만들어 제출하면 요지 변경의 원인이 될 수 있습니다.');
        if (states.some(([, state]) => state === 'deleted')) notes.push('「삭제」한 보정서는 최종본에서 완전히 지웁니다(이전 판은 남깁니다).');
        box.querySelector('.amend-states-warning')!.textContent = notes.join(' ');
      };
      for (const select of box.querySelectorAll('select')) select.addEventListener('change', warn);
    },
    submit: (box) =>
      chosen(box)
        .filter(([item, state]) => state !== (item.submitted ? 'submitted' : 'excluded'))
        .map(([item, state]) => [item.name, state]),
  });
}
