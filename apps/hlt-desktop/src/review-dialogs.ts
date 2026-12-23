// 편집기의 검토 창: 보정안 불러오기 · 보정 근거 · 제출 전 점검 · 청구항 인용 점검.
// 「그 자리로」 단추는 창을 접고(고른 것은 그대로) 부른 쪽이 준 함수로 문서를 옮긴다.
import type {
  CitationIssueDto,
  ClaimBasisDto,
  DescriptionNoteDto,
  ProposedClaimDto,
  ReviewOutcomeDto,
  ReviewReportDto,
  SubmitIssueDto,
} from './contracts';
import { osKeys } from './keys';
import { basisDraft, escapeHtml } from './text';
import { ask, bindToDocument, foldable, openWindow } from './windows';

/** 제출 전 점검 종류 → 묶음 이름(점검 창 · 일괄 점검 표의 열). */
export const SUBMIT_GROUPS: [SubmitIssueDto['kind'], string][] = [
  ['unnumbered', '빈 식별번호'],
  ['figure_missing', '도면이 없는 「도 N」'],
  ['figure_unmentioned', '본문이 말하지 않는 도면'],
  ['figure_unlisted', '【도면의 간단한 설명】에 없는 도면'],
  ['sign_unused', '본문에 안 나오는 부호'],
  ['signs_unread', '읽지 못한 【부호의 설명】'],
  ['sign_names', '같은 부호 · 다른 이름(괄호 안 = 쓰인 수)'],
  ['sign_shared', '같은 이름 · 다른 부호(한두 번만 다른 부호)'],
  ['citation', '청구항 인용'],
  ['multiple_citation', '다중 인용 항의 다중 인용(「청구항 1 내지 3」 · 「선행 청구항들」 꼴)'],
  ['claim_ending', '마침표로 끝나지 않는 청구항'],
  ['duplicate_heading', '두 번 나온 청구항 · 도면 번호'],
  ['empty_heading', '본문이 없는 표제'],
  ['representative', '대표도'],
  ['abstract_long', '요약 길이(권장 400자)'],
  ['spacing', '띄어쓰기(공백 두 칸 · 문장부호 앞 · 문단 끝 · 전각 공백)'],
  ['sequence_file', '서열목록 파일'],
  ['title_format', '발명의 명칭 꼴(한글{English})'],
  ['structure', '식별항목(짝 · 자리 · 번호 · 순서 · 필수)'],
  ['heading_style', '식별항목 · 명칭에 글자 속성'],
  ['image', '도면 · 대표도 그림'],
  ['claim_body', '청구항 번호 · 내용'],
  ['table', '표'],
  ['table_without_table', '표가 없는 【표】(내용이나 표제가 제출파일에서 빠집니다)'],
  ['table_in_section', '표를 실을 수 없는 항목의 표(제출파일을 만들 수 없습니다)'],
  ['heading_folded', '제출파일에 따로 실리지 않는 항목(내용이 앞 항목에 붙습니다)'],
  ['heading_dropped', '제출파일에서 표제가 빠지는 항목'],
  ['opinion_object', '의견서의 그림 · 표(제출파일을 만들 수 없습니다)'],
  ['format', '표준서식과 다른 줄 간격 · 글자 크기(280% · 12pt)'],
];
/** 점검 창에만 보이는 알림(제출파일 만들기를 막지 않고 · 일괄 점검에서도 세지 않는다). */
const SUBMIT_NOTICES: [SubmitIssueDto['kind'], string][] = [['representative_missing', '【대표도】 없음(없는 출원이면 괜찮습니다)']];

export type ReviewChoice = { claims: ProposedClaimDto[]; tracked: boolean; notes: DescriptionNoteDto[] };

/** 보정안 불러오기 창: 보정안 고르기 · 상세설명 오기 후보(바른 말 고쳐 쓰기) · 도면 할 일. 취소면 null. */
export function askReview(
  root: HTMLElement,
  report: ReviewReportDto,
  on: { find: (note: DescriptionNoteDto) => void; closed: () => void },
): Promise<ReviewChoice | null> {
  const summary = (claims: ProposedClaimDto[]) => {
    const changed = claims.filter((c) => c.before.length > 0 && c.after.length > 0 && c.before.join() !== c.after.join());
    const deleted = claims.filter((c) => c.after.length === 0);
    const added = claims.filter((c) => c.before.length === 0);
    const list = (items: ProposedClaimDto[]) => items.map((c) => c.number).join(', ');
    return [
      changed.length ? `바뀐 항 ${list(changed)}` : '',
      deleted.length ? `삭제 ${list(deleted)}` : '',
      added.length ? `새 항 ${list(added)}` : '',
    ]
      .filter(Boolean)
      .join(' · ');
  };
  const proposals = report.proposals
    .map(
      (proposal, index) => `<label class="review-proposal"><input type="radio" name="proposal" value="${index}"${
        index === 0 ? ' checked' : ''
      }> ${escapeHtml(proposal.label)} — ${escapeHtml(summary(proposal.claims) || '바뀐 청구항 없음')}${
        proposal.tracked ? '' : ' <em>(추적 변경 없음 · 보정 전 대조 생략)</em>'
      }</label>`,
    )
    .join('');
  const notes = report.notes
    .map(
      (note, index) => `<label class="review-note" title="${escapeHtml(note.sentence)}"><input type="checkbox" data-note="${index}"${
        note.right && !note.positional && report.matches[index] > 0 ? ' checked' : ''
      }> [${note.paragraphs.join('], [')}] “${escapeHtml(note.wrong)}” → <input class="review-right" data-note="${index}" size="16" value="${escapeHtml(
        note.right ?? '',
      )}" placeholder="바른 말"> <small>(${
        report.matches[index] > 0
          ? `<button type="button" class="review-goto" data-note="${index}" title="그 자리로 — 창을 접고 찾기 막대로">${report.matches[index]}곳</button>`
          : '0곳'
      }${
        note.positional ? ' · 한 자리만 고치라는 정정 — 화면에서 직접' : ''
      })</small></label>`,
    )
    .join('');
  const figures = report.figures
    .map((figure) => `<li title="${escapeHtml(figure.sentence)}">도 ${escapeHtml(figure.number)} — 그림 위 오른쪽 클릭 「그림 바꾸기…」</li>`)
    .join('');
  let drop = () => {};
  return ask<ReviewChoice | null>(root, {
    className: 'item-ask review-ask',
    html: `<strong>보정안 불러오기</strong>
      ${report.proposals.length ? `<fieldset><legend>청구항</legend>${proposals}<label class="review-proposal"><input type="radio" name="proposal" value="-1"> 청구항은 걸지 않음</label></fieldset>` : ''}
      ${notes ? `<fieldset><legend>상세설명 오기 정정(고른 것만 · 그 번호 문단 안에서)</legend>${notes}</fieldset>` : ''}
      ${figures ? `<fieldset><legend>도면(새 그림이 있어야 한다)</legend><ul>${figures}</ul></fieldset>` : ''}
      <button type="submit">걸기</button><button type="button" class="item-cancel">취소</button>
      <span class="item-hint">걸고 나서 화면에서 확인 · 손본 뒤 「보정서」를 누르세요 · 되돌리기 한 번에 전부 돌아갑니다</span>`,
    cancelled: null,
    focus: 'button[type="submit"]',
    closed: () => {
      drop();
      on.closed();
    },
    wire: (box) => {
      // 「N곳」: 창을 접고 찾기 막대로 그 번호 문단 안에서 차례로.
      const strip = foldable(root, box, '보정안 창 다시 열기');
      drop = strip.drop;
      for (const button of box.querySelectorAll<HTMLButtonElement>('.review-goto')) {
        button.addEventListener('click', () => {
          strip.fold();
          on.find(report.notes[Number(button.dataset.note)]);
        });
      }
    },
    submit: (box) => {
      const chosen = Number(box.querySelector<HTMLInputElement>('input[name="proposal"]:checked')?.value ?? -1);
      const proposal = report.proposals[chosen];
      const picked = report.notes.flatMap((note, index) => {
        const checked = box.querySelector<HTMLInputElement>(`input[type="checkbox"][data-note="${index}"]`)!.checked;
        const right = box.querySelector<HTMLInputElement>(`.review-right[data-note="${index}"]`)!.value;
        return checked && right ? [{ ...note, right }] : [];
      });
      return { claims: proposal?.claims ?? [], tracked: proposal?.tracked ?? false, notes: picked };
    },
  });
}

/** 보정안을 건 결과 한 줄. */
export function reviewSummary(outcome: ReviewOutcomeDto, figures: number): string {
  const list = (items: string[]) => items.join(', ');
  const notes = outcome.notes_applied.reduce((sum, [, count]) => sum + count, 0);
  return [
    outcome.claims_changed.length ? `바뀐 항 ${list(outcome.claims_changed)}` : '',
    outcome.claims_deleted.length ? `삭제 ${list(outcome.claims_deleted)}` : '',
    outcome.claims_added.length ? `새 항 ${list(outcome.claims_added)}` : '',
    outcome.claims_failed.length
      ? `못 건 항 ${outcome.claims_failed.map(([number, why]) => `${number}(${why})`).join(', ')}`
      : '',
    notes ? `오기 ${notes}곳 정정` : '',
    figures ? `도면 ${figures}개는 「그림 바꾸기…」로` : '',
  ]
    .filter(Boolean)
    .join(' · ') || '바뀐 것이 없습니다';
}

/** 보정 근거 창: 청구항 · 새 말마다 근거 후보(체크 · 누르면 그 단락으로) → 초안 글(고쳐 쓸 수 있다) → 복사 · 새 의견서.
 *  `on.go` = 식별번호 단락으로(없는 번호면 거짓 — 창을 접지 않는다). */
export function askBasis(
  root: HTMLElement,
  basis: ClaimBasisDto[],
  on: { go: (number: string) => boolean; closed: () => void },
): Promise<{ kind: 'copy' | 'opinion'; text: string } | null> {
  const phraseCount = basis.reduce((sum, claim) => sum + claim.phrases.length, 0);
  const hitRow = (hit: ClaimBasisDto['phrases'][number]['hits'][number], c: number, p: number, h: number) => `
    <label class="basis-hit">
      <input type="checkbox" data-c="${c}" data-p="${p}" data-h="${h}"${
        (h === 0 && (hit.exact || hit.score >= 0.8)) || (h === 1 && hit.exact) ? ' checked' : ''
      }>
      <button type="button" class="basis-go" data-number="${hit.number}" title="그 단락으로 가기(창을 접습니다)">【${hit.number}】</button>
      <span class="basis-match ${hit.exact ? 'exact' : ''}">${hit.exact ? '통째로' : `낱말 ${Math.round(hit.score * 100)}%`}</span>
      <span class="basis-quote" title="${escapeHtml(hit.quote)}">${escapeHtml(hit.quote)}</span>
      <span class="basis-figures">${hit.figures.length ? `도 ${hit.figures.map(escapeHtml).join(', ')}` : ''}</span>
    </label>`;
  const cards = basis
    .map(
      (claim, c) => `<section class="basis-claim">
        <header><strong>청구항 ${claim.claim}</strong><span class="basis-badge ${claim.added ? 'added' : ''}">${claim.added ? '새 항' : '바뀐 항'}</span></header>
        ${claim.phrases
          .map(
            (phrase, p) => `<div class="basis-phrase">
              <div class="basis-phrase-text"><span class="basis-label">새로 넣은 말</span>${escapeHtml(phrase.text)}</div>
              ${
                phrase.hits.length
                  ? `<div class="basis-hits">${phrase.hits.slice(0, 3).map((hit, h) => hitRow(hit, c, p, h)).join('')}${
                      phrase.hits.length > 3
                        ? `<div class="basis-more" hidden>${phrase.hits
                            .slice(3)
                            .map((hit, h) => hitRow(hit, c, p, h + 3))
                            .join('')}</div><button type="button" class="basis-more-toggle">후보 ${phrase.hits.length - 3}개 더 보기</button>`
                        : ''
                    }</div>`
                  : '<div class="basis-none">근거 단락을 찾지 못했습니다 — 초안에 직접 쓰세요.</div>'
              }
            </div>`,
          )
          .join('')}
      </section>`,
    )
    .join('');
  return new Promise((resolve) => {
    let answer: { kind: 'copy' | 'opinion'; text: string } | null = null;
    // 화면 전체를 덮는 창(왼쪽 = 청구항별 근거 후보 · 오른쪽 = 초안) — 좁으면 위아래로.
    const { shade, close } = openWindow(
      root,
      'claim-basis-shade',
      `<form class="basis-ask" role="dialog" aria-label="보정 근거">
        <header class="basis-head">
          <div><h2>보정 근거</h2><p>청구항 ${basis.length}개 · 새로 넣은 말 ${phraseCount}개 — 근거로 쓸 단락을 고르면 의견서 초안이 바로 바뀝니다.</p></div>
          <button type="button" class="item-cancel basis-close" aria-label="닫기">✕</button>
        </header>
        <div class="basis-body">
          <div class="basis-list">${cards}</div>
          <aside class="basis-side">
            <label for="basis-draft">의견서 초안 <small>고쳐 쓸 수 있습니다 · 체크를 바꾸면 다시 만듭니다</small></label>
            <textarea id="basis-draft" class="basis-draft" spellcheck="false"></textarea>
            <div class="basis-actions">
              <button type="button" class="basis-copy primary">글 복사</button>
              <button type="button" class="basis-opinion">새 의견서로 열기</button>
            </div>
          </aside>
        </div></form>`,
      () => {
        strip.drop();
        on.closed();
        resolve(answer);
      },
    );
    const strip = foldable(root, shade, '보정 근거 창 다시 열기');
    const box = shade.querySelector<HTMLFormElement>('.basis-ask')!;
    const draft = box.querySelector<HTMLTextAreaElement>('.basis-draft')!;
    const redraft = () => {
      draft.value = basisDraft(
        basis.map((claim, c) => ({
          ...claim,
          phrases: claim.phrases.map((phrase, p) => ({
            ...phrase,
            hits: phrase.hits.filter(
              (_, h) => box.querySelector<HTMLInputElement>(`input[data-c="${c}"][data-p="${p}"][data-h="${h}"]`)!.checked,
            ),
          })),
        })),
      );
    };
    redraft();
    box.addEventListener('change', (event) => {
      if ((event.target as HTMLElement).matches('input[type="checkbox"]')) redraft();
    });
    const take = (kind: 'copy' | 'opinion') => () => {
      answer = { kind, text: draft.value };
      close();
    };
    box.querySelector('.basis-copy')!.addEventListener('click', take('copy'));
    box.querySelector('.basis-opinion')!.addEventListener('click', take('opinion'));
    box.querySelector('.item-cancel')!.addEventListener('click', close);
    shade.addEventListener('mousedown', (event) => {
      if (event.target === shade) close();
    });
    for (const button of box.querySelectorAll<HTMLButtonElement>('.basis-go')) {
      button.addEventListener('click', () => {
        if (on.go(button.dataset.number!)) strip.fold();
      });
    }
    for (const toggle of box.querySelectorAll<HTMLButtonElement>('.basis-more-toggle')) {
      toggle.addEventListener('click', () => {
        const more = toggle.previousElementSibling as HTMLElement;
        more.hidden = !more.hidden;
        toggle.textContent = more.hidden ? `후보 ${more.children.length}개 더 보기` : '후보 접기';
      });
    }
    box.addEventListener('submit', (event) => event.preventDefault());
    box.querySelector<HTMLButtonElement>('.basis-copy')!.focus();
  });
}

const doubleSpace = (issue: SubmitIssueDto) => issue.kind === 'spacing' && issue.detail.startsWith('공백 두 칸');

/** 제출 전 점검 창: 종류별 목록 · 「가기」는 창을 접고 그 문단으로 · 그래도 만들기(참) / 멈추기(거짓).
 *  `viewOnly` = 보기만(제출파일을 만들지 않는다) · `focusId` = 그 문단의 줄에 표시.
 *  `fixFormat` = 고친 문단 수(못 고치면 null) · `fixSpaces` = 고친 뒤 다시 점검한 목록(못 고치면 null). */
export function askSubmit(
  root: HTMLElement,
  issues: SubmitIssueDto[],
  on: {
    go: (id: string) => void;
    fixFormat: () => Promise<number | null>;
    fixSpaces: () => Promise<SubmitIssueDto[] | null>;
    closed: () => void;
  },
  { viewOnly = false, focusId = null }: { viewOnly?: boolean; focusId?: string | null } = {},
): Promise<boolean> {
  const groups = [...SUBMIT_GROUPS, ...SUBMIT_NOTICES]
    .map(([kind, title]) => {
      const rows = issues
        .map((issue, index) => ({ issue, index }))
        .filter(({ issue }) => issue.kind === kind)
        .map(
          ({ issue, index }) =>
            `<li>${issue.paragraph_id ? `<button type="button" class="submit-go" data-index="${index}">가기</button> ` : ''}${issue.code ? `<code class="submit-code" title="통특기 매뉴얼 오류코드">${escapeHtml(issue.code)}</code> ` : ''}${escapeHtml(issue.detail)}</li>`,
        )
        .join('');
      const fix =
        kind === 'spacing' && issues.some(doubleSpace)
          ? '<button type="button" class="submit-fix-spaces">공백 두 칸 → 한 칸으로 모두 고치기</button>'
          : kind === 'format'
            ? '<button type="button" class="submit-fix-format">표준서식으로 모두 고치기</button>'
            : '';
      return rows ? `<fieldset><legend>${title}</legend>${fix}<ul>${rows}</ul></fieldset>` : '';
    })
    .join('');
  let drop = () => {};
  const answer = ask<boolean>(root, {
    className: 'item-ask review-ask submit-ask',
    html: `<strong>제출 전 점검 — ${issues.length}건</strong>${groups}
      ${viewOnly ? '<button type="button" class="item-cancel">닫기</button>' : '<button type="submit">그래도 만들기</button><button type="button" class="item-cancel">멈추기</button>'}`,
    cancelled: false,
    focus: 'button[type="submit"], .item-cancel',
    submit: () => true,
    closed: () => {
      drop();
      on.closed();
    },
    wire: (box) => {
      const strip = foldable(root, box, '점검 창 다시 열기');
      drop = strip.drop;
      const done = (button: HTMLElement, text: string) =>
        button.replaceWith(Object.assign(document.createElement('p'), { textContent: osKeys(text) }));
      const format = box.querySelector<HTMLButtonElement>('.submit-fix-format');
      format?.addEventListener('click', async () => {
        format.disabled = true;
        const changed = await on.fixFormat();
        if (changed === null) return void (format.disabled = false);
        format.closest('fieldset')!.querySelector('ul')!.remove();
        done(format, `${changed}문단을 표준서식(줄 간격 280% · 12pt)으로 고쳤습니다(⌘Z로 되돌리기).`);
      });
      const spaces = box.querySelector<HTMLButtonElement>('.submit-fix-spaces');
      spaces?.addEventListener('click', async () => {
        spaces.disabled = true;
        // 표 칸 글은 고치지 않는다 — 다시 점검해 남은 곳만 둔다.
        const now = await on.fixSpaces();
        if (now === null) return void (spaces.disabled = false);
        const left = new Set(now.filter(doubleSpace).map((issue) => issue.paragraph_id));
        for (const go of spaces.parentElement!.querySelectorAll<HTMLButtonElement>('.submit-go')) {
          const issue = issues[Number(go.dataset.index)];
          if (doubleSpace(issue) && !left.has(issue.paragraph_id)) go.closest('li')!.remove();
        }
        done(spaces, `공백 두 칸을 한 칸으로 고쳤습니다(⌘Z로 되돌리기).${left.size ? ` 표 칸 ${left.size}곳은 직접 고치세요.` : ''}`);
      });
      for (const button of box.querySelectorAll<HTMLButtonElement>('.submit-go')) {
        button.addEventListener('click', () => {
          strip.fold();
          on.go(issues[Number(button.dataset.index)].paragraph_id!);
        });
      }
    },
  });
  if (focusId) {
    const index = issues.findIndex((issue) => issue.paragraph_id === focusId);
    const here = root.querySelector<HTMLElement>(`.submit-ask .submit-go[data-index="${index}"]`)?.closest('li');
    here?.classList.add('submit-focus');
    here?.scrollIntoView({ block: 'center' });
  }
  return answer;
}

/** 보정서 앞 청구항 인용 점검: 문제 목록(누르면 그 항으로) · 「그래도 만들기」면 true. */
export function askCitations(
  root: HTMLElement,
  issues: CitationIssueDto[],
  on: { go: (claim: number) => void; closed: () => void },
): Promise<boolean> {
  const what: Record<CitationIssueDto['kind'], (cited: string) => string> = {
    mis_reference: (cited) => `자기 항 · 뒤 항 · 없는 항(${cited})을 인용`,
    removed: (cited) => `지운 청구항 ${cited}을(를) 인용`,
    duplicate_multiple: () => '다중 인용 항을 다시 다중 인용(중복 다중참조)',
    no_alternative: () => '「내지」 범위 뒤에 「어느」가 없습니다(택일어 미사용)',
    range_mis_reference: (cited) => `범위 안에 자기 항 · 뒤 항 · 없는 항(${cited})`,
    and_citation: () => '「및 · 과 · 와」로 묶어 인용(택일적이 아닙니다)',
    range_no_alternative: () => '범위 인용 뒤에 「어느」가 없습니다',
    range_duplicate_multiple: () => '다중 인용 항을 다시 다중 인용하는지 보세요(중복 다중참조)',
  };
  const app = new Set<CitationIssueDto['kind']>([
    'removed',
    'range_mis_reference',
    'and_citation',
    'range_no_alternative',
    'range_duplicate_multiple',
  ]);
  return ask<boolean>(root, {
    className: 'item-ask citation-ask',
    html: `<strong>청구항 인용 점검 — ${issues.length}건</strong><ul>${issues
      .map(
        (issue, index) => `<li><button type="button" class="citation-go" data-index="${index}">청구항 ${issue.claim}</button> ${what[
          issue.kind
        ](issue.cited.join(', '))}${app.has(issue.kind) ? ' <small>(특허로 점검 페이지는 못 잡는 것)</small>' : ''}</li>`,
      )
      .join('')}</ul>
      <button type="submit">그래도 만들기</button><button type="button" class="item-cancel">취소</button>`,
    cancelled: false,
    focus: 'button[type="submit"]',
    submit: () => true,
    closed: on.closed,
    wire: (box) => {
      bindToDocument(box);
      for (const button of box.querySelectorAll<HTMLButtonElement>('.citation-go')) {
        button.addEventListener('click', () => on.go(issues[Number(button.dataset.index)].claim));
      }
    },
  });
}
