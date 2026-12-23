// 「도구」 · 설정 쪽 창: 보일 값과 할 일만 받아 그린다. 문서 · 커서는 편집기(`editor.ts`)가 갖고 있다.
import { osKeys } from './keys';
import { escapeHtml } from './text';
import { foldable, openWindow } from './windows';
import type { ImportNoteDto, KeptVersionDto, SettingsDto } from './contracts';

type Snippet = SettingsDto['snippets'][number];

const cells = (tag: 'th' | 'td', row: string[]) => row.map((cell) => `<${tag}>${escapeHtml(cell)}</${tag}>`).join('');

/** 표 창(부호 목록 · 문서 통계 · 일괄 처리 결과 …): 제목 · 머리 · 줄. `go` 가 있는 줄은 「가기」, `csv` 를 주면 「CSV 로 저장」. */
export function openTable(
  root: HTMLElement,
  table: { title: string; header: string[]; rows: { cells: string[]; go?: string | null }[]; className: string },
  acts: { jump?: (id: string) => void; csv?: () => void },
  closed: () => void,
) {
  const { title, header, rows, className } = table;
  const withGo = rows.some((row) => row.go);
  const { shade, close } = openWindow(
    root,
    className,
    `<div class="basis-ask batch-ask"><header><strong>${escapeHtml(title)}</strong>${
      acts.csv ? '<button type="button" class="batch-csv">CSV 로 저장</button>' : ''
    }<button type="button" class="batch-close">닫기</button></header><div class="batch-body"><table><thead><tr>${cells('th', header)}${
      withGo ? '<th></th>' : ''
    }</tr></thead><tbody>${rows
      .map(
        (row, index) =>
          `<tr>${cells('td', row.cells)}${
            withGo ? `<td>${row.go ? `<button type="button" class="table-go" data-index="${index}">가기</button>` : ''}</td>` : ''
          }</tr>`,
      )
      .join('')}</tbody></table></div></div>`,
    closed,
  );
  for (const button of shade.querySelectorAll<HTMLButtonElement>('.table-go')) {
    button.addEventListener('click', () => {
      close();
      acts.jump?.(rows[Number(button.dataset.index)].go!);
    });
  }
  if (acts.csv) shade.querySelector('.batch-csv')!.addEventListener('click', acts.csv);
}

/**
 * 불러온 원고에서 HLT 로 옮기지 못한 것: 종류별 말 · 처음 나온 곳. 「가기」는 창을 접고 그 문단으로 간다(띠를 누르면 다시 보인다).
 * `find` = 자리 글이 가리키는 문단(없으면 단추를 안 단다). 창을 접은 동안 문단이 늘고 줄 수 있어 누를 때마다 다시 찾는다.
 */
export function openImportNotes(
  root: HTMLElement,
  notes: ImportNoteDto[],
  find: (place: string) => { id: string; same: number } | null,
  jump: (found: { id: string; same: number }) => void,
  closed: () => void,
) {
  // 연 제출파일에서 못 읽은 것은 직접 넣을 것이 아니다 — 넣으면 보정서에 새로 쓴 글로 나간다.
  const filed = notes.some((note) => note.kind === 'unread_paragraph' || note.kind === 'sequence_list');
  const [title, advice] = filed
    ? [
        '제출파일에서 읽지 못한 것',
        '보정서에는 고친 곳만 담기니, 보정서만 만들 때는 그대로 두세요. 이 문서로 새 제출파일 · Word · PDF를 만들면 아래 내용이 빠집니다.',
      ]
    : ['원고에서 옮기지 못한 것', '원고와 견줘, 필요한 내용은 직접 넣으세요.'];
  const { shade } = openWindow(
    root,
    'import-notes-shade',
    `<div class="basis-ask batch-ask"><header><strong>${title}</strong><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><p>${advice}</p><table><thead><tr>${cells('th', ['무엇', '처음 나온 곳', ''])}</tr></thead><tbody>${notes
      .map(
        (note, index) =>
          `<tr>${cells('td', [note.message, note.place])}<td>${find(note.place) ? `<button type="button" class="table-go" data-index="${index}">가기</button>` : ''}</td></tr>`,
      )
      .join('')}</tbody></table></div></div>`,
    () => {
      strip.drop();
      closed();
    },
  );
  const strip = foldable(root, shade, '옮기지 못한 것 다시 보기');
  for (const button of shade.querySelectorAll<HTMLButtonElement>('.table-go')) {
    button.addEventListener('click', () => {
      const found = find(notes[Number(button.dataset.index)].place);
      if (!found) return button.replaceWith('그 문단이 없습니다');
      strip.fold();
      jump(found);
    });
  }
}

/** 설정 창: 숫자 칸 · 켬/끔 → 저장(모든 탭에 바로). */
export function openSettingsWindow(root: HTMLElement, current: SettingsDto, save: (change: Partial<SettingsDto>) => void, closed: () => void) {
  const { shade, close } = openWindow(
    root,
    'settings-shade',
    `<form class="basis-ask settings-ask"><header><strong>설정</strong></header>
      <label>자동 저장 간격 <input name="autosave" type="number" min="1" max="60" value="${current.autosave_minutes}"> 분 — 고친 뒤 손을 멈추면 복구본을 둡니다(쉬지 않고 쳐도 5분에 한 번은 둡니다)</label>
      <label>이전 판 보관 <input name="keep" type="number" min="1" max="100" value="${current.history_keep}"> 개 — 파일마다 최근 판만</label>
      <label>이전 판 보관 기간 <input name="days" type="number" min="1" max="365" value="${current.history_days}"> 일 — 지난 판은 지웁니다</label>
      <label>문서 배율 <input name="zoom" type="number" min="50" max="200" step="10" value="${Math.round(current.zoom * 100)}"> % — ${osKeys('⌘+ · ⌘− · ⌘0')}</label>
      <label><input name="marks" type="checkbox"${current.marks_default ? ' checked' : ''}> 문단부호(↵)를 기본으로 보이기</label>
      <div class="settings-buttons"><button type="submit">저장</button><button type="button" class="settings-cancel">취소</button></div></form>`,
    closed,
  );
  const form = shade.querySelector<HTMLFormElement>('form')!;
  const number = (name: string, fallback: number) => {
    const value = Number(form.querySelector<HTMLInputElement>(`[name="${name}"]`)!.value);
    return Number.isFinite(value) && value > 0 ? value : fallback;
  };
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    save({
      autosave_minutes: Math.round(number('autosave', current.autosave_minutes)),
      history_keep: Math.round(number('keep', current.history_keep)),
      history_days: Math.round(number('days', current.history_days)),
      zoom: number('zoom', current.zoom * 100) / 100,
      marks_default: form.querySelector<HTMLInputElement>('[name="marks"]')!.checked,
    });
    close();
  });
  shade.querySelector('.settings-cancel')!.addEventListener('click', close);
  form.querySelector<HTMLInputElement>('input')!.focus();
}

/** 상용구 창: 넣기 · 고치기 · 지우기 · 새로. `save` 는 바뀐 목록을 두고, 끝나면 부른 쪽이 창을 다시 연다. */
export function openSnippetWindow(
  root: HTMLElement,
  list: Snippet[],
  acts: { insert: (text: string) => void; save: (next: Snippet[]) => void },
  closed: () => void,
) {
  const { shade, close } = openWindow(
    root,
    'snippet-shade',
    `<div class="basis-ask batch-ask"><header><strong>상용구</strong><button type="button" class="snippet-new">새 상용구</button><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><table><tbody>${list
      .map(
        (snippet, index) =>
          `<tr><td><strong>${escapeHtml(snippet.name)}</strong></td><td class="snippet-text">${escapeHtml(snippet.text)}</td><td><button type="button" class="snippet-insert" data-index="${index}">넣기</button><button type="button" class="snippet-edit" data-index="${index}">고치기</button><button type="button" class="snippet-delete" data-index="${index}">지우기</button></td></tr>`,
      )
      .join('')}</tbody></table>${list.length ? '' : '<p>상용구가 없습니다 — 「새 상용구」로 만드세요.</p>'}</div></div>`,
    closed,
  );
  const at = (button: Element) => Number((button as HTMLElement).dataset.index);
  for (const button of shade.querySelectorAll('.snippet-insert')) {
    button.addEventListener('click', () => {
      close();
      acts.insert(list[at(button)].text);
    });
  }
  for (const button of shade.querySelectorAll('.snippet-delete')) {
    button.addEventListener('click', () => acts.save(list.filter((_, index) => index !== at(button))));
  }
  const edit = (index: number | null) => {
    const old = index === null ? { name: '', text: '' } : list[index];
    const form = document.createElement('form');
    form.className = 'snippet-form';
    form.innerHTML = `<label>이름 <input name="name" value="${escapeHtml(old.name)}" required></label><label>문구 <textarea name="text" rows="5" required>${escapeHtml(old.text)}</textarea></label><div class="settings-buttons"><button type="submit">저장</button><button type="button" class="snippet-cancel">취소</button></div>`;
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      const name = form.querySelector<HTMLInputElement>('[name="name"]')!.value.trim();
      const text = form.querySelector<HTMLTextAreaElement>('[name="text"]')!.value;
      if (!name || !text) return;
      acts.save(index === null ? [...list, { name, text }] : list.map((snippet, k) => (k === index ? { name, text } : snippet)));
    });
    form.querySelector('.snippet-cancel')!.addEventListener('click', () => form.remove());
    shade.querySelector('.batch-body')!.prepend(form);
    form.querySelector<HTMLInputElement>('input')!.focus();
  };
  shade.querySelector('.snippet-new')!.addEventListener('click', () => edit(null));
  for (const button of shade.querySelectorAll('.snippet-edit')) button.addEventListener('click', () => edit(at(button)));
}

/** 이전 판 창: 저장이 덮기 전에 남긴 판(새것부터). `compare` 면 견줄 판을 고르고, 아니면 새 탭에 열 판을 고른다. 그냥 닫으면 `null`. */
export function pickKeptVersion(root: HTMLElement, kept: KeptVersionDto[], compare: boolean, closed: () => void): Promise<number | null> {
  return new Promise((done) => {
    let picked: number | null = null;
    const { shade, close } = openWindow(
      root,
      'history-shade',
      `<div class="basis-ask batch-ask"><header><strong>이전 판</strong><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><p>${
        compare
          ? '저장할 때 덮인 판입니다. 「이 판에 견주기」를 누르면 보정 표시가 그 판에 견준 바뀐 글을 보입니다 — 문서는 그대로입니다.'
          : '저장할 때 덮인 판입니다. 「열기」는 새 탭에 이름 없는 문서로 엽니다 — 원본은 그대로이고, 저장하면 이름을 묻습니다.'
      }</p><table><thead><tr><th>저장한 때</th><th>크기</th><th></th></tr></thead><tbody>${kept
        .map(
          (item, index) =>
            `<tr><td>${escapeHtml(item.saved)}</td><td>${Math.max(1, Math.round(item.size / 1024)).toLocaleString()} KB</td><td><button type="button" class="${compare ? 'history-pick' : 'history-open'}" data-index="${index}">${compare ? '이 판에 견주기' : '열기'}</button></td></tr>`,
        )
        .join('')}</tbody></table></div></div>`,
      () => {
        closed();
        done(picked);
      },
    );
    for (const button of shade.querySelectorAll<HTMLButtonElement>('.history-pick, .history-open')) {
      button.addEventListener('click', () => {
        picked = Number(button.dataset.index);
        close();
      });
    }
  });
}

export interface PaletteCommand {
  label: string;
  hint: string;
  enabled: boolean;
  run: () => void;
}

/** 명령 찾기 창: 이름 · 설명으로 거르고 ↑↓ · Enter 로 고른다. 지금 못 쓰는 명령을 고르면 `refuse` 를 부르고 창은 둔다. */
export function openPaletteWindow(root: HTMLElement, commands: PaletteCommand[], refuse: (command: PaletteCommand) => void, closed: () => void) {
  const { shade, close } = openWindow(
    root,
    'palette-shade',
    '<div class="palette"><input class="palette-text" type="text" placeholder="명령 이름 · 설명(예: 대비표, 일괄, 원문)" aria-label="명령 찾기"><ul class="palette-list"></ul></div>',
    closed,
  );
  const field = shade.querySelector<HTMLInputElement>('.palette-text')!;
  const list = shade.querySelector<HTMLUListElement>('.palette-list')!;
  let shown: PaletteCommand[] = [];
  let active = 0;
  const runAt = (index: number) => {
    const command = shown[index];
    if (!command) return;
    if (!command.enabled) {
      refuse(command);
      return;
    }
    close();
    command.run();
  };
  const render = () => {
    const query = field.value.trim().toLowerCase();
    // 이름에 든 것을 먼저, 설명에만 든 것은 뒤에(「통계」 → 「문서 통계」가 「도구」보다 앞).
    const named = commands.filter((command) => command.label.toLowerCase().includes(query));
    shown = [...named, ...commands.filter((command) => !named.includes(command) && command.hint.toLowerCase().includes(query))];
    active = Math.min(active, Math.max(0, shown.length - 1));
    list.replaceChildren(
      ...shown.map((command, index) => {
        const item = document.createElement('li');
        item.className = `${index === active ? 'active' : ''}${command.enabled ? '' : ' off'}`.trim();
        item.textContent = command.label;
        item.title = command.hint;
        item.addEventListener('click', () => runAt(index));
        return item;
      }),
    );
  };
  field.addEventListener('input', () => {
    active = 0;
    render();
  });
  field.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      active = (active + (event.key === 'ArrowDown' ? 1 : shown.length - 1)) % Math.max(1, shown.length);
      render();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      runAt(active);
    }
  });
  shade.addEventListener('click', (event) => {
    if (event.target === shade) close();
  });
  render();
  field.focus();
}
