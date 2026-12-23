// 편집 화면(P5): 도구 막대 · 구조 창 · 쪽 화면 · 문단 고치기 창.
// 쪽은 보일 때 한 쪽씩 받아 그린다. 고치면 문서 전체가 다시 구워지고 보이는 쪽을 다시 받는다.
import { listen } from '@tauri-apps/api/event';
import { caretMove, isWindows, osKeys, type MoveUnit } from './keys';

/** 윈도는 창 탭이 없어 새 창으로 열린다 — 이름도 그렇게. */
const NEW_TAB = isWindows() ? '새 창' : '새 탭';
import { claimsStart, createPinnedPane } from './pinned-pane';
import { installDrop } from './drop';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Menu } from '@tauri-apps/api/menu';
import { createLiveChecks, createRevisionedFetch } from './live-checks';
import { createSourceSync } from './source-sync';
import {
  editorImage,
  editorHistoryList,
  editorHistoryOpen,
  takeUpdatedFrom,
  editorOpenReadOnly,
  settingsGet,
  settingsSet,
  type SettingsDto,
  editorInsertFigure,
  editorLog,
  editorMergeParagraph,
  editorCellText,
  editorCellPosition,
  editorDeleteTable,
  editorInsertTable,
  editorTableEdit,
  type TableOperationDto,
  type CellPositionDto,
  editorExportAmendment,
  editorExportComparisonTable,
  editorFinAmendments,
  editorSetFinAmendments,
  editorReadReview,
  editorAmendmentBasis,
  editorAmendmentMarks,
  editorComparePick,
  editorCompareHistory,
  editorAutosave,
  editorBatchCheck,
  editorBatchGenerate,
  editorBatchStop,
  editorSaveCsv,
  editorRenumberPlan,
  editorSignTable,
  editorFixDoubleSpaces,
  editorReplaceTexts,
  editorSourcePick,
  editorSourceLoad,
  editorSourceAlign,
  editorSourcePin,
  editorSourceUnpinAll,
  editorSourceClose,
  editorSourceRemembered,
  editorOpenDropped,
  editorImportDropped,
  editorParagraphKeys,
  editorApplyReview,
  editorClaimIssues,
  editorClaimParents,
  editorSubmissionChecks,
  editorLiveChecks,
  editorStandardizeFormat,
  editorPastePicture,
  editorExportFin,
  editorFind,
  editorReplace,
  type FindFormatDto,
  type FindOptionsDto,
  type FindMatchDto,
  type ReplaceFormatDto,
  editorReplaceCellText,
  editorToggleFormat,
  editorToggleFormatSpans,
  editorPasteFormatted,
  editorFormattedHtml,
  editorDeleteRange,
  type CharacterFormatDto,
  editorOpen,
  editorImport,
  editorImportFinish,
  editorCp949Scan,
  editorNewOpinion,
  editorNewSpecification,
  editorNewTab,
  editorInsertItem,
  editorInsertStandardHeading,
  editorInsertSequenceListing,
  editorInsertPicture,
  editorResizeImage,
  editorReplacePicture,
  editorRemoveItems,
  editorClose,
  editorOpenPending,
  editorPage,
  editorPrintPdf,
  editorExportDocx,
  editorRedo,
  editorReplaceText,
  editorReplaceTextPageBreak,
  editorSetAlignment,
  editorShiftIndent,
  BODY_INDENT,
  editorSave,
  editorSaveAs,
  editorCloseDocument,
  editorUndo,
  editorView,
  type Alignment,
  type EditorViewDto,
  type PlannedPageDto,
  type AmendmentMarksDto,
  type CitationIssueDto,
  type SubmitIssueDto,
  type SourceDto,
  type AlignmentDto,
  type ParagraphMarkDto,
  type DescriptionNoteDto,
  type ReviewOutcomeDto,
} from './contracts';
import { documentStats, htmlRuns, landingOf, nestClaims, outlineTree, repeatedSentences, renderPage, sectionOf } from './editor-view';
import type { OutlineNode } from './editor-view';
import { openHelp as openTourList, runTour, TOURS } from './tour';
import {
  caretLines,
  caretPoint,
  carry,
  changeEnd,
  hit,
  isCell,
  lineEdge,
  previewDelete,
  previewInsert,
  selectionBoxes,
  vertical,
  wordEdge,
  type Caret,
} from './page-caret';
import {
  type Figure,
  openStructureDrawer,
  rasterize,
  renderChemistry,
  renderLatex,
} from './figure-editor';
import { recognizeFormula } from './formula-ocr';
import { describe } from './describe-error';
import { icon, BOOK_ICON } from './icons';
import { type Release, RELEASES_URL, releaseNotesHtml } from './release-notes';
import {
  changedPart,
  CP949_SUSPECT,
  escapeHtml,
  goTarget,
  ITEM_KINDS,
  shortenPaths,
  STANDARD_HEADINGS,
  standardName,
  toCsv,
} from './text';
import {
  askAmendmentStates,
  askFigureRange,
  askGo,
  askNumber,
  askPictureScale,
  askRemoval,
  askSpecification,
  askStandardHeading,
  askTableSize,
  reviewCp949,
} from './dialogs';
import { askBasis, askCitations, askReview, askSubmit, reviewSummary, SUBMIT_GROUPS } from './review-dialogs';
import { openWindow } from './windows';

const SCALE = 1.3;
/** 단축키 모음(도움말). */
const SHORTCUTS: [string, string][] = [
  ['⌘O', '열기'],
  ['⌘T · ⌘N', NEW_TAB],
  ['⌘S · ⇧⌘S', '저장 · 다른 이름으로 저장'],
  ['⌘W', '탭 닫기'],
  ['⌘Z · ⇧⌘Z', `되돌리기 · 다시 하기${isWindows() ? '(Ctrl+Y 도 된다)' : ''}`],
  ['⌘F', '찾기 · 바꾸기'],
  ['Enter · ⇧Enter', '(찾을 글 칸에서) 다음 · 앞 결과'],
  ['⌘G', '식별번호 · 청구항 · 도면 · 표제로 가기'],
  ['⌘K', '명령 찾기(이름을 쳐서 실행)'],
  ['⌘] · ⌘[', '다음 · 앞 고친 곳'],
  ['⌘+ · ⌘− · ⌘0', '문서 확대 · 축소 · 실제 크기(툴바는 그대로)'],
  ['⌘,', '설정'],
  ['⌘B · ⌘I · ⌘U', '굵게 · 기울임 · 밑줄'],
  ['⌘Enter', '강제 쪽나눔'],
  ['Tab · ⇧Tab', '표 칸 이동 · 본문은 탭 넣기 · 들여쓰기 취소'],
  ['⌘A · ⌘C · ⌘X · ⌘V', '모두 선택 · 복사 · 잘라내기 · 붙여넣기'],
  // 커서 움직임은 맥 · 윈도의 관습이 달라 글자 바꿈(osKeys)으로 안 된다.
  ...((isWindows()
    ? [
        ['Ctrl+← · Ctrl+→', '낱말씩 이동(Shift 와 함께 누르면 고르기)'],
        ['Ctrl+Backspace · Ctrl+Delete', '앞 · 뒤 낱말 지우기'],
        ['Ctrl+Home · Ctrl+End', '문서 처음 · 끝'],
      ]
    : [
        ['⌥← · ⌥→', '낱말씩 이동(⇧ 와 함께 누르면 고르기)'],
        ['⌥⌫ · ⌥⌦', '앞 · 뒤 낱말 지우기'],
        ['⌘← · ⌘→ · ⌘⌫', '줄 처음 · 줄 끝 · 줄 처음까지 지우기'],
        ['⌘↑ · ⌘↓', '문서 처음 · 끝'],
      ]) as [string, string][]),
  ['두 번 · 세 번 누르기', '낱말 · 문단 고르기'],
  ['Page Up · Page Down', '한 화면 위 · 아래로 넘기기(커서는 그대로)'],
  ['Esc', '창 · 찾기 막대 · 투어 닫기'],
];

/** 처음 실행 안내를 본 적이 있는지(브라우저 저장 — 못 쓰면 매번 묻지 않고 넘어간다). */
const TOUR_SEEN = 'seoan.tour.seen';

/** 자동 저장: 마지막 고침 뒤 이만큼 손을 멈추면 복구본을 둔다(설정 「자동 저장 간격」의 기본값). */
export const AUTOSAVE_MS = 120_000;

/** 쉬지 않고 쳐도 복구본이 이보다 오래 묵지 않게(ms) · 묵었으면 이만큼만 쉬어도 둔다. */
const AUTOSAVE_CAP = 300_000;
const AUTOSAVE_PAUSE = 1_000;

/** 잘라내기가 클립보드를 기다리는 한도(ms) — 답이 없으면 글을 지우지 않는다. */
const CLIPBOARD_WAIT = 3_000;

/** 고르며 끌 때 쪽 창 끝에서 이만큼(px) 안이면 화면을 흘린다. */
const PULL_EDGE = 24;

/** 문서를 파일로 내는 단추 — 조합 중인 글자까지 다 들어간 뒤에 한다. */
const WRITES_FILE = new Set(['save', 'save-as', 'close-document', 'pdf', 'docx', 'fin', 'amend']);

/** 문서 배율 한 걸음 · 범위(50~200%). */
export function nextZoom(zoom: number, step: -1 | 0 | 1): number {
  if (step === 0) return 1;
  return Math.min(2, Math.max(0.5, Math.round((zoom + step * 0.1) * 10) / 10));
}

export function mountEditor(root: HTMLElement): void {
  /** 쪽 그리기 배율(pt → 화면 px) — 문서 배율(설정 · ⌘+ ⌘− ⌘0)이 곱해진다. 툴바 · 개요는 그대로. */
  let scale = SCALE;
  root.innerHTML = osKeys(`
    <div class="editor">
      <div class="editor-toolbar" role="toolbar">
        <div class="tb-group" role="group" aria-label="파일">
          <button type="button" data-action="open" title="열기 (⌘O) — HLT · 제출파일(.fin · .hlz)을 엽니다 · 최근 문서는 메뉴 「파일」">${icon('open')}<span>열기</span></button>
          <button type="button" data-action="new-menu" title="새로 만들기 — 새 의견서 · 워드/XML/HML로 HLT 만들기 · ${NEW_TAB}(⌘T)">${icon('fileNew')}<span>새로 만들기 ▾</span></button>
          <button type="button" data-action="save" disabled title="저장 — 연 HLT 에 덮어쓰기 (⌘S)">${icon('save')}<span>저장</span></button>
          <button type="button" data-action="save-as" disabled title="다른 이름으로 저장 (⇧⌘S)">${icon('saveAs')}</button>
          <button type="button" data-action="close-document" disabled title="문서 닫기 — 저장하지 않은 고침이 있으면 묻습니다">${icon('close')}<span>닫기</span></button>
        </div>
        <div class="tb-hidden" hidden>
          <button type="button" data-action="new-opinion" title="새 의견서 — 빈 의견서(【의견내용】)를 새로 만듭니다">${icon('opinion')}<span>새 의견서</span></button>
          <button type="button" data-action="new-spec" title="새 명세서 — 특허 · 실용신안 · PCT 국내진입 빈 명세서(통특기 새문서와 같은 꼴)">${icon('fileNew')}<span>새 명세서</span></button>
          <button type="button" data-action="import" title="워드/XML로 HLT 만들기 — 워드 · 한글(.hwp · .hwpx) · KIPO XML · HML 을 불러와 새 HLT 로 만듭니다">${icon('import')}<span>워드/XML로 HLT 만들기</span></button>
          <button type="button" data-action="new-tab" title="${NEW_TAB} (⌘T · ⌘N)">${icon('tab')}<span>${NEW_TAB}</span></button>
          <button type="button" data-action="open-read-only" title="읽기 전용으로 열기 — 원본을 실수로 고치지 않게(사본은 「다른 이름으로 저장」)"><span>읽기 전용으로 열기</span></button>
          <button type="button" data-action="history" disabled title="이전 판 — 저장할 때 덮인 판을 골라 새 탭에서 엽니다(최근 판 · 지난 날수는 설정)"><span>이전 판</span></button>
          <button type="button" data-action="settings" title="설정 (⌘,) — 자동 저장 간격 · 이전 판 보관 · 문서 배율 · 문단부호 기본"><span>설정</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="편집">
          <button type="button" data-action="undo" disabled title="되돌리기 (⌘Z)">${icon('undo')}</button>
          <button type="button" data-action="redo" disabled title="다시 하기 (⇧⌘Z)">${icon('redo')}</button>
          <button type="button" data-action="find" disabled title="찾기 · 바꾸기 (⌘F) — 대소문자 · 낱말 · 정규식 옵션 · 식별번호 · 청구항으로 가기는 ⌘G">${icon('find')}<span>찾기</span></button>
        </div>
        <div class="tb-group panel-formats" role="group" aria-label="글자">
          <button type="button" data-format="bold" title="굵게 (⌘B)"><b>가</b></button>
          <button type="button" data-format="italic" title="기울임 (⌘I)"><i>가</i></button>
          <button type="button" data-format="underline" title="밑줄 (⌘U)"><u>가</u></button>
          <button type="button" data-format="superscript" title="위첨자">x<sup>2</sup></button>
          <button type="button" data-format="subscript" title="아래첨자">x<sub>2</sub></button>
        </div>
        <div class="tb-group panel-aligns" role="group" aria-label="문단">
          <button type="button" data-action="align-justified" disabled title="양쪽 정렬 (커서가 있는 문단)">${icon('justify')}</button>
          <button type="button" data-action="align-center" disabled title="가운데 정렬 (커서가 있는 문단)">${icon('center')}</button>
          <button type="button" data-action="align-left" disabled title="왼쪽 정렬 (커서가 있는 문단)">${icon('left')}</button>
          <button type="button" data-action="align-right" disabled title="오른쪽 정렬 (커서가 있는 문단)">${icon('right')}</button>
          <button type="button" data-action="indent" disabled title="들여쓰기 — 문단 전체를 한 단 오른쪽으로 (커서가 있는 문단)">${icon('indent')}</button>
          <button type="button" data-action="outdent" disabled title="들여쓰기 취소 — 문단 전체를 한 단 왼쪽으로 (커서가 있는 문단 · ⇧Tab)">${icon('outdent')}</button>
        </div>
        <div class="tb-group" role="group" aria-label="넣기">
          <button type="button" data-action="math" disabled title="수식 넣기(LaTeX)">${icon('math')}<span>수식</span></button>
          <button type="button" data-action="chem" disabled title="화학식 넣기(구조식)">${icon('chem')}<span>화학식</span></button>
          <button type="button" data-action="table" disabled title="표 넣기(커서 문단 아래 · 고치기는 표 칸 위 우클릭) · 쪽나눔은 ⌘Enter">${icon('table')}<span>표</span></button>
          <button type="button" data-action="snippets" disabled title="상용구 — 자주 쓰는 문구를 골라 커서 자리에 넣습니다 · 만들기 · 고치기 · 지우기 · ⌘K 로 이름을 쳐서 넣기">${icon('snippet')}<span>상용구</span></button>
          <button type="button" data-action="sequence-list" disabled title="서열목록 넣기 — ST.26(XML) 파일을 골라 발명의 설명 끝에 【서열목록】 · 첨부 줄을 넣습니다(파일은 제출파일을 만들 때 함께 싣습니다)">${icon('sequence')}<span>서열목록</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="보기">
          <button type="button" data-action="marks" aria-pressed="true" title="문단부호 보기 — 문단 끝 ↵ 를 보이거나 숨깁니다(화면에만)">${icon('marks')}<span>문단부호</span></button>
          <button type="button" data-action="source" disabled title="원문 나란히 — 원문(.docx · .pdf · XLIFF)을 오른쪽에 두고 문장 단위로 함께 움직입니다(다시 누르면 닫기)">${icon('columns')}<span>원문 나란히</span></button>
          <button type="button" data-action="pinned" aria-pressed="false" disabled title="고정 창 — 문서를 읽기 전용으로 한 벌 더 쪽 위에 띄워, 청구범위를 보며 상세한 설명을 고칩니다(다시 누르면 닫기)">${icon('pinned')}<span>고정 창</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="도구">
          <button type="button" data-action="tools" disabled title="도구 — 번호 다시 매기기 · 부호 목록 · 문서 통계 · 되풀이 문장 · 고친 곳 이동(⌘[ ⌘]) · 모든 명령은 ⌘K">${icon('wrench')}<span>도구 ▾</span></button>
          <button type="button" data-action="batch" title="일괄 처리 — 폴더 안 워드 · XML 을 HLT 로 · 폴더 안 문서마다 제출 전 점검">${icon('layers')}<span>일괄 처리 ▾</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="보정(OA 대응)">
          <button type="button" data-action="review" disabled title="검토보고서 불러오기 — OA 검토보고서(워드)의 보정안 · 오기 정정을 골라 편집기에 겁니다">${icon('import')}<span>검토보고서</span></button>
          <button type="button" data-action="amend-marks" aria-pressed="false" disabled title="보정 표시 — 옆에서 고른 기준에 견준 바뀐 글(넣은 글 · 지운 자리 · 바뀐 문단)을 쪽 위에 보입니다">${icon('diff')}<span>보정 표시</span></button>
          <select class="amend-base" aria-label="보정 표시 · 보정 근거의 기준" title="견줄 기준 — 연 뒤 고친 것 · 원출원(최종본 안 보정서까지) · 이전 판(저장할 때 덮인 판) · 다른 파일(HLT · 최종본 · 워드)">
            <option value="">연 뒤 고친 것</option>
            <option value="original">원출원</option>
            <option value="history">이전 판…</option>
            <option value="file">다른 파일…</option>
          </select>
          <button type="button" data-action="basis" disabled title="보정 근거 — 바뀐 청구항의 새 말이 있는 원출원 명세서 단락 · 의견서 인용 문장 초안">${icon('evidence')}<span>보정 근거</span></button>
          <button type="button" data-action="amend" disabled title="보정서 만들기 — 청구항 인용을 먼저 점검하고 보정서(.dta)를 만들어 최종본(.fin)에 더한 뒤 보정서를 새 탭에 보여 줍니다">${icon('amend')}<span>보정서</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="내보내기">
          <button type="button" data-action="pdf" disabled title="PDF로 인쇄">${icon('print')}<span>PDF</span></button>
          <button type="button" data-action="docx" disabled title="Word로 저장(표제 포함 · 식별번호 없음)">${icon('word')}<span>Word</span></button>
          <button type="button" data-action="fin" disabled title="제출파일 만들기(.hlz · .fin) — 만들기 전에 제출 전 점검을 보여 줍니다">${icon('send')}<span>제출파일</span></button>
        </div>
        <div class="tb-group" role="group" aria-label="도움말">
          <button type="button" data-action="help" title="도움말 — 기능별 투어(화면 위에서 차례로 짚어 줍니다) · 단축키 모음">${icon('help')}<span>도움말</span></button>
        </div>
        <span class="seal" aria-hidden="true">書案</span>
        <span class="editor-status" aria-live="polite"></span>
        <button type="button" class="review-left" hidden title="걸지 않은 오기 정정 — 누를 때마다 다음 정정을 찾기 막대로"></button>
        <span class="editor-error" role="alert" hidden title="눌러서 닫기"></span>
      </div>
      <div class="find-bar" hidden>
        <label>찾을 글 <input class="find-text" type="text" placeholder="(비우면 서식만으로)"></label>
        <button type="button" class="find-option" data-option="case_insensitive" aria-pressed="false" title="대소문자 무시">Aa</button>
        <button type="button" class="find-option" data-option="whole_word" aria-pressed="false" title="낱말 단위 — 뒤에 조사는 붙어도 됩니다(「기판」은 「기판은」 · 「기판의」에 걸리고 「기판부」에는 안 걸립니다)">단어</button>
        <button type="button" class="find-option" data-option="regex" aria-pressed="false" title="정규식(바꿀 글에 $1 · $2 …)">.*</button>
        <select class="find-range" aria-label="찾을 범위">
          <option value="">전체</option>
          <option value="description">상세설명만</option>
          <option value="claims">청구항만</option>
          <option value="span">고른 곳만</option>
        </select>
        <span class="find-scope" hidden><span></span> <button type="button" data-action="find-unscope" title="범위 풀기">✕</button></span>
        <select class="find-format" aria-label="찾을 서식">
          <option value="">서식 상관없음</option>
          <option value="superscript">위첨자</option>
          <option value="subscript">아래첨자</option>
          <option value="bold">굵게</option>
          <option value="italic">기울임</option>
          <option value="underline">밑줄</option>
          <option value="plain">서식 없음</option>
        </select>
        <button type="button" data-action="find-next" title="다음 찾기 (Enter) · 앞 결과는 ⇧Enter">다음 찾기</button>
        <span class="sep"></span>
        <label>바꿀 글 <input class="replace-text" type="text"></label>
        <select class="replace-format" aria-label="바꿀 서식">
          <option value="keep">서식 그대로</option>
          <option value="superscript">위첨자로</option>
          <option value="subscript">아래첨자로</option>
          <option value="normal">보통 글자로(첨자 없앰)</option>
          <option value="bold">굵게 더하기</option>
          <option value="italic">기울임 더하기</option>
          <option value="underline">밑줄 더하기</option>
          <option value="clear">서식 모두 없앰</option>
        </select>
        <button type="button" data-action="replace-one">바꾸기</button>
        <button type="button" data-action="replace-all">모두 바꾸기</button>
        <span class="find-count"></span>
        <button type="button" data-action="find-close" title="닫기">✕</button>
      </div>
      <textarea class="caret-input" aria-label="쪽 위 입력" autocomplete="off" spellcheck="false"></textarea>
      <div class="editor-body">
        <nav class="editor-outline" aria-label="구조"></nav>
        <div class="editor-center">
          <section class="editor-pinned" hidden aria-label="고정 창"></section>
          <div class="pinned-grip" hidden role="separator" aria-orientation="horizontal" title="끌어서 고정 창 높이를 바꿉니다"></div>
          <div class="editor-pages" tabindex="0"></div>
          <button type="button" class="live-strip" hidden title="제출 전 점검 목록을 엽니다(문서는 바뀌지 않습니다)"></button>
          <div class="zoom-box" role="group" aria-label="문서 배율">
            <button type="button" data-action="zoom-out" title="문서 축소 (⌘−) " aria-label="문서 축소">${icon('zoomOut')}</button>
            <button type="button" data-action="zoom-reset" class="zoom-level" title="문서 실제 크기 (⌘0) — 지금 문서 배율" aria-label="문서 실제 크기">100%</button>
            <button type="button" data-action="zoom-in" title="문서 확대 (⌘+) " aria-label="문서 확대">${icon('zoomIn')}</button>
          </div>
        </div>
        <section class="desk-empty" aria-labelledby="desk-title">
          <h1 id="desk-title" class="desk-mark" lang="ko-Hani" aria-label="서안">書案</h1>
          <div class="desk-start">
            <p class="desk-lede">책상이 비어 있습니다.<br>펼칠 문서를 고르세요.</p>
            <button type="button" class="desk-go primary" data-start="open">${icon('open')}<span>열기</span><kbd>⌘O</kbd></button>
            <button type="button" class="desk-go" data-start="import">${icon('import')}<span>워드/XML로 HLT 만들기</span></button>
            <button type="button" class="desk-go" data-start="new-opinion">${icon('opinion')}<span>새 의견서</span></button>
            <button type="button" class="desk-go" data-start="new-spec">${icon('fileNew')}<span>새 명세서</span></button>
            <p class="desk-hint">HLT · 제출파일(.fin · .hlz)을 엽니다. 모든 명령은 <kbd>⌘K</kbd>, 기능 투어는 「도움말」에 있습니다.</p>
          </div>
        </section>
        <aside class="editor-source" hidden aria-label="원문"><div class="source-head"></div><div class="source-body"></div></aside>
      </div>
      <div class="figure-dialog" hidden>
        <div class="figure-box">
          <p class="figure-title"></p>
          <div class="figure-draw-toggle" hidden><button type="button" data-action="figure-draw">그리기 판 열기</button></div>
          <div class="figure-drawer" hidden></div>
          <textarea class="figure-input" rows="5" spellcheck="false"></textarea>
          <div class="figure-ocr" hidden>
            <button type="button" data-action="figure-read" title="클립보드의 수식 그림을 LaTeX 로 읽는다(그림은 이 컴퓨터 밖으로 나가지 않는다)">그림에서 읽기</button>
            <button type="button" data-action="figure-bold" title="고른 글자를 굵게(\\boldsymbol)">굵게</button>
            <span class="figure-ocr-note" aria-live="polite"></span>
          </div>
          <img class="figure-source" alt="읽은 원본 그림" hidden>
          <div class="figure-preview"></div>
          <label>크기(pt) 가로 <input class="figure-width" type="number" min="1" max="500" step="1">
            세로 <input class="figure-height" type="number" min="1" max="700" step="1"></label>
          <p class="figure-error" aria-live="polite"></p>
          <div class="panel-actions">
            <button type="button" data-action="figure-insert">넣기</button>
            <button type="button" data-action="figure-cancel">취소</button>
          </div>
        </div>
      </div>
    </div>`);
  const q = <T extends Element>(selector: string) => root.querySelector<T>(selector)!;
  const pagesRoot = q<HTMLDivElement>('.editor-pages');
  const outlineRoot = q<HTMLElement>('.editor-outline');
  const status = q<HTMLSpanElement>('.editor-status');
  const dialog = q<HTMLElement>('.figure-dialog');
  const figureTitle = q<HTMLParagraphElement>('.figure-title');
  const figureInput = q<HTMLTextAreaElement>('.figure-input');
  const figurePreview = q<HTMLDivElement>('.figure-preview');
  const figureWidth = q<HTMLInputElement>('.figure-width');
  const figureHeight = q<HTMLInputElement>('.figure-height');
  const figureError = q<HTMLParagraphElement>('.figure-error');
  let figureKind: 'math' | 'chemistry' = 'math';
  const drawer = q<HTMLDivElement>('.figure-drawer');
  const drawToggle = q<HTMLDivElement>('.figure-draw-toggle');
  let drawerOpen = false;
  let figure: Figure | null = null;
  let previewTimer = 0;

  async function preview() {
    try {
      figure =
        figureKind === 'math'
          ? await renderLatex(figureInput.value)
          : await renderChemistry(figureInput.value);
      figurePreview.innerHTML = figure.svg;
      figureWidth.value = figure.widthPt.toFixed(0);
      figureHeight.value = figure.heightPt.toFixed(0);
      figureError.textContent = '';
    } catch (error) {
      figure = null;
      figurePreview.replaceChildren();
      figureError.textContent = String(error instanceof Error ? error.message : error);
    }
  }
  figureInput.addEventListener('input', () => {
    window.clearTimeout(previewTimer);
    previewTimer = window.setTimeout(() => void preview(), 250);
  });
  // 그림에서 읽기: 캡처한 수식 그림 → LaTeX(앱 안의 모델). 원본을 미리보기 위에 두고 사람이 대조한다 — 굵은 글씨는 자주 틀린다.
  const figureOcr = q<HTMLDivElement>('.figure-ocr');
  const figureNote = q<HTMLSpanElement>('.figure-ocr-note');
  const figureSource = q<HTMLImageElement>('.figure-source');
  const OCR_NOTE = '캡처한 수식 그림을 붙여 넣어도 됩니다 · 굵은 글씨는 틀릴 수 있으니 원본과 대조하세요';
  /** 읽기 차례 — 읽는 사이 창을 닫거나 다시 읽으면 늦게 온 결과는 버린다. */
  let reading = 0;
  function resetOcr() {
    reading++;
    figureOcr.hidden = figureKind !== 'math';
    figureNote.textContent = OCR_NOTE;
    URL.revokeObjectURL(figureSource.src);
    figureSource.removeAttribute('src');
    figureSource.hidden = true;
  }
  async function readFormula(picture: Blob) {
    const turn = ++reading;
    URL.revokeObjectURL(figureSource.src);
    figureSource.src = URL.createObjectURL(picture);
    figureSource.hidden = false;
    figureNote.textContent = '수식을 읽는 중… (처음 한 번은 10초쯤 걸립니다)';
    try {
      const latex = await recognizeFormula(picture);
      if (turn !== reading) return;
      figureInput.value = latex;
      figureNote.textContent = OCR_NOTE;
      await preview();
    } catch (error) {
      if (turn === reading) figureNote.textContent = `읽지 못했습니다 — ${error instanceof Error ? error.message : String(error)}`;
    }
  }
  figureInput.addEventListener('paste', (event) => {
    const picture = [...(event.clipboardData?.files ?? [])].find((file) => file.type.startsWith('image/'));
    if (figureKind !== 'math' || !picture) return;
    event.preventDefault();
    void readFormula(picture);
  });
  // 가로를 바꾸면 세로는 비율대로.
  figureWidth.addEventListener('input', () => {
    if (figure) figureHeight.value = ((Number(figureWidth.value) * figure.heightPt) / figure.widthPt).toFixed(0);
  });

  function openFigure(kind: 'math' | 'chemistry') {
    if (inCell(caret?.paragraph)) return;
    if (!caret) {
      say('넣을 자리를 먼저 고르세요 — 쪽에서 문단을 누르면 그 뒤에 넣습니다.');
      return;
    }
    figureKind = kind;
    figureTitle.textContent =
      kind === 'math' ? '수식 넣기 — LaTeX (예: \\frac{a+b}{c} = x^2)' : '화학식 넣기 — SMILES 또는 Molfile (예: c1ccccc1O)';
    figureInput.value = kind === 'math' ? 'x = \\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}' : 'c1ccc2c(c1)ccc(n2)O';
    dialog.hidden = false;
    drawToggle.hidden = kind !== 'chemistry';
    drawer.hidden = !(kind === 'chemistry' && drawerOpen);
    resetOcr();
    void preview();
    figureInput.focus();
  }

  let view: EditorViewDto | null = null;
  // 찾기 결과(지금 판 기준) · 지금 보고 있는 결과 차례.
  let found: FindMatchDto[] = [];
  let foundAt = -1;
  let foundKey = '';
  /** 찾은 판(다시 구우면 오프셋이 낡는다 — 판이 바뀌면 다시 찾는다). */
  let foundView: EditorViewDto | null = null;
  let pages = new Map<number, PlannedPageDto>();
  /** 그림 번호 → 그려 둔 그림(blob URL). 번호는 문서 안 차례라, 그림이 늘거나 바뀌면 같은 번호가 다른 그림을 가리킨다 — 그때마다 새로 받는다. */
  let images = new Map<number, string>();
  const forgetPictures = () => {
    for (const url of images.values()) URL.revokeObjectURL(url);
    images = new Map();
  };
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) void drawPage(Number((entry.target as HTMLElement).dataset.index));
      }
    },
    { root: pagesRoot, rootMargin: '600px 0px' },
  );

  const say = (text: string) => {
    text = osKeys(text);
    status.textContent = shortenPaths(text);
    status.title = text;
  };
  // 낙관: 저장 · 제출파일 · 보정서가 끝나면 상태 줄 옆에 한 번 찍는다(화면 장식 · 알림은 상태 줄이 한다).
  const seal = q<HTMLSpanElement>('.seal');
  seal.addEventListener('animationend', () => seal.classList.remove('stamped'));
  const stamp = () => {
    seal.classList.remove('stamped');
    void seal.offsetWidth;
    seal.classList.add('stamped');
  };
  // 빈 책상(문서 없음) 시작 화면 — 단추는 툴바의 같은 동작을 누른다.
  const deskEmpty = q<HTMLElement>('.desk-empty');
  for (const button of deskEmpty.querySelectorAll<HTMLButtonElement>('[data-start]')) {
    button.addEventListener('click', () => q<HTMLButtonElement>(`[data-action="${button.dataset.start}"]`).click());
  }
  // 실패는 상태 줄(곧 덮인다)이 아니라 따로 남기고(눌러서 닫기) 기록 파일에도 쓴다 — 원인을 나중에 볼 수 있게.
  const errorBox = q<HTMLSpanElement>('.editor-error');
  errorBox.addEventListener('click', () => (errorBox.hidden = true));
  /** 끝까지 보여야 하는 알림(눌러서 닫기). */
  const warn = (text: string) => {
    say(text);
    errorBox.textContent = text;
    errorBox.hidden = false;
  };
  const fail = (label: string, error: unknown) => {
    const text = `${label} 실패: ${describe(error)}`;
    say(text);
    errorBox.textContent = text;
    errorBox.hidden = false;
    void editorLog(`${label} 실패 ${JSON.stringify(error)}`).catch(() => {});
  };
  const enable = () => {
    for (const action of ['save', 'save-as', 'close-document', 'undo', 'redo', 'find', 'pdf', 'docx', 'fin', 'review', 'amend-marks', 'basis', 'amend', 'math', 'chem', 'table', 'snippets', 'sequence-list', 'history', 'align-justified', 'align-center', 'align-left', 'align-right', 'indent', 'outdent', 'source', 'pinned', 'tools']) {
      q<HTMLButtonElement>(`[data-action="${action}"]`).disabled = !view;
    }
  };

  async function drawPage(index: number) {
    const host = pagesRoot.querySelector<HTMLElement>(`.nk-page[data-index="${index}"]`);
    if (!host || host.dataset.drawn === '1') return;
    host.dataset.drawn = '1';
    // 받는 사이 다시 구웠거나(고침) 다른 문서를 열었으면 버린다 — 옛 쪽이 새 판 위에 그려지지 않게(새 판이 쪽을 다시 부른다).
    const edition = pages;
    let page = pages.get(index);
    if (!page) {
      try {
        page = await editorPage(index);
      } catch (error) {
        if (pages !== edition) return;
        host.dataset.drawn = '0'; // 다시 보이면 다시 받는다
        return fail(`${index + 1}쪽 그리기`, error);
      }
      if (pages !== edition) return;
      pages.set(index, page);
    }
    for (const image of page.images) {
      if (images.has(image.object_code)) continue;
      const cache = images;
      try {
        const bytes = await editorImage(image.object_code);
        if (images !== cache) return; // 그사이 그림이 바뀌었을 수 있다
        images.set(image.object_code, URL.createObjectURL(new Blob([bytes], { type: 'image/png' })));
        if (pages !== edition) return;
      } catch (error) {
        // 그림 하나를 못 읽어도 그 쪽의 글은 보인다(빈 쪽으로 두지 않는다).
        if (pages !== edition) return;
        fail(`${index + 1}쪽 그림 읽기`, error);
      }
    }
    host.replaceChildren(renderPage(page, scale, (code) => images.get(code) ?? null));
    drawNumbers(host, page);
    drawMarks(host, page);
    drawAmendMarks(host, page);
    drawTargetMark(host);
    paint();
    markCurrent();
    // 커서가 안 보이는 채 새 쪽이 그려졌다 — 스크롤 직후엔 맨 위 문단을 못 정했을 수 있으니 한 번 더(원문 창만 움직이니 다시 그려지지 않는다).
    if (sourceSync.shown) sourceSync.followTop(topParagraph());
  }

  /** 식별번호(최종본을 연 문서): 통특기처럼 문단 첫 줄 왼쪽 여백에 [0001](본문 왼쪽 끝 바로 앞에 오른쪽 맞춤). */
  function drawNumbers(host: HTMLElement, page: PlannedPageDto) {
    const lines = page.lines.filter((line) => line.paragraph && !line.cell && line.stops?.length);
    if (lines.length === 0) return;
    const margin = Math.min(...lines.map((line) => line.stops![0]));
    for (const line of lines) {
      if (line.start !== 0) continue;
      const own = paragraphOf(line.paragraph!)?.number;
      const number = own ?? planned.get(line.paragraph!);
      if (!number || number === '+') continue; // + = 새 문단(번호 없음)
      const mark = document.createElement('span');
      mark.className = own ? 'nk-pnum' : 'nk-pnum planned';
      if (!own) mark.title = '제출파일을 만들 때 매겨질 식별번호';
      mark.textContent = `[${number}]`;
      mark.style.right = `${(pageWidth() - margin + 3) * scale}px`;
      mark.style.top = `${(line.top + 2) * scale}px`;
      mark.style.fontSize = `${8 * scale}px`;
      host.append(mark);
    }
  }
  const pageWidth = () => view?.page_width ?? 595;

  /** 문단부호 보기: 문단이 끝나는 줄 끝에 ↵(빈 문단 포함 · 화면에만 — 인쇄 · 저장엔 없다). */
  let showMarks = true; // 기본으로 켠다(사용자 요청) · 설정 「문단부호 기본」이 바꾼다
  function drawMarks(host: HTMLElement, page: PlannedPageDto) {
    if (!showMarks) return;
    for (const line of page.lines) {
      if (!line.paragraph || line.cell || line.start === undefined || !line.stops?.length) continue;
      if (line.start + line.stops.length - 1 !== charsOf(line.paragraph).length) continue;
      // ↵ 를 그림으로 그린다(글꼴 글자는 화살표가 글줄 가운데에 떠 있다) — 바닥이 글자 바닥선(마침표 높이)에 닿게.
      const mark = document.createElement('span');
      mark.className = 'nk-pmark';
      mark.innerHTML = PARAGRAPH_MARK;
      mark.style.left = `${(line.stops.at(-1)! + 1) * scale}px`;
      mark.style.top = `${(line.top + BASELINE - MARK_HEIGHT) * scale}px`;
      mark.style.width = `${MARK_WIDTH * scale}px`;
      mark.style.height = `${MARK_HEIGHT * scale}px`;
      host.append(mark);
    }
  }

  /** 상시 점검: 문서 칸 왼쪽 아래 띠의 건수(오류 · 경고 · 누르면 점검 목록). 설정 「상시 점검 표시」가 끈다(`liveWanted`). */
  let liveWanted = true;
  const liveStrip = q<HTMLButtonElement>('.live-strip');
  const live = createLiveChecks({
    fetch: () => (root.isConnected ? editorLiveChecks() : Promise.reject(new Error('닫힌 편집기'))),
    revision: () => view?.revision ?? 0,
    draw() {}, // 여백 표시는 뺐다 — 띠의 건수만 보인다
    strip(errors, warnings) {
      liveStrip.hidden = false;
      liveStrip.textContent = errors + warnings === 0 ? '점검 통과' : `점검 오류 ${errors} · 경고 ${warnings}`;
      liveStrip.className = `live-strip ${errors ? 'has-error' : warnings ? 'has-warning' : 'clean'}`;
    },
  });
  /** 문서를 열었거나(`opening`) 고쳤을 때: 표시 대상이 아니면(끔 · 의견서) 다 걷고, 맞으면 열 땐 바로 · 고칠 땐 손을 멈춘 뒤 점검. */
  function syncLive(opening: boolean) {
    if (!liveWanted || view?.live_checks === false) {
      live.stop();
      liveStrip.hidden = true;
    } else if (opening) {
      live.stop(); // 옛 문서의 늦은 점검 결과가 새 문서 위에 그려지지 않게(같은 탭 문서 교체)
      liveStrip.hidden = true;
      void live.now();
    } else live.touch();
  }
  /** 점검 창을 보기만 하는 꼴로(제출파일을 만들지 않는다) · 그 항목에 표시. */
  async function openChecks(focusId: string | null) {
    if (root.querySelector('.submit-ask')) return;
    try {
      const issues = await editorSubmissionChecks();
      if (issues.length === 0) return say('점검 통과 — 걸리는 곳이 없습니다.');
      void submitReview(issues, { viewOnly: true, focusId });
    } catch (error) {
      fail('점검', error);
    }
  }
  liveStrip.addEventListener('click', () => void openChecks(null));

  /** 보정 표시: 최종본에 견준 넣은 글(연두 바탕) · 지운 자리(빨간 쐐기 — 올리면 지운 글) · 바뀐 문단(왼쪽 막대). */
  let showAmend = false;
  let amendMarks = new Map<string, ParagraphMarkDto>();
  function drawAmendMarks(host: HTMLElement, page: PlannedPageDto) {
    if (!showAmend) return;
    for (const line of page.lines) {
      if (!line.paragraph || line.cell || line.start === undefined || !line.stops?.length) continue;
      const mark = amendMarks.get(line.paragraph);
      if (!mark) continue;
      const stops = line.stops;
      const from = line.start;
      const to = from + stops.length - 1;
      const last = to === charsOf(line.paragraph).length;
      overlay(host, 'nk-chg', stops[0] - 7, line.top, 2);
      for (const [a, b] of mark.inserted) {
        const start = Math.max(a, from);
        const end = Math.min(b, to);
        if (end > start) overlay(host, 'nk-ins', stops[start - from], line.top, stops[end - from] - stops[start - from]);
      }
      for (const [at, text] of mark.deleted) {
        if (at < from || at > to || (at === to && !last)) continue;
        const wedge = overlay(host, 'nk-del', stops[at - from] - 1.5, line.top, 3);
        wedge.title = `지움: ${text}`;
      }
    }
  }
  const amendBase = q<HTMLSelectElement>('.amend-base');
  /** 보정 표시 · 보정 근거의 기준이 원출원인가(기본 = 연 뒤 고친 것). */
  const fromOriginal = () => amendBase.value === 'original';
  /** 고른 파일 · 이전 판은 같은 길(백엔드가 하나만 쥔다). */
  const fromFile = () => amendBase.value === 'file' || amendBase.value === 'history';
  const fileOption = q<HTMLOptionElement>('.amend-base option[value="file"]');
  const historyOption = q<HTMLOptionElement>('.amend-base option[value="history"]');
  /** 상태줄에 보일 기준 이름. */
  const baseName = () =>
    fromOriginal() ? '원출원' : amendBase.value === 'history' ? historyOption.textContent! : fromFile() ? fileOption.textContent! : '연 뒤 고친 것';
  let lastBase = '';
  /** 문서가 바뀌면(닫기 · 같은 탭에서 다른 문서) 기준도 처음으로 — 옛 문서의 기준이 남아 틀린 안내가 나가지 않게. */
  function resetAmendBase() {
    amendBase.value = lastBase = '';
    fileOption.textContent = '다른 파일…';
    historyOption.textContent = '이전 판…';
  }
  amendBase.addEventListener('change', async () => {
    if (amendBase.value === 'history') {
      // 「이전 판…」: 이전 판 창을 고르기 모드로(닫으면 앞 기준으로).
      const name = await pickHistory();
      if (!name) {
        amendBase.value = lastBase;
        return;
      }
      historyOption.textContent = name;
      if (!showAmend) {
        q<HTMLButtonElement>('[data-action="amend-marks"]').click();
        lastBase = amendBase.value;
        return;
      }
    } else if (fromFile()) {
      // 「다른 파일…」: 고를 때마다 새로 고른다(취소하면 앞 기준으로).
      say('견줄 파일 여는 중…');
      const name = await editorComparePick().catch((error) => (fail('견줄 파일', error), null));
      if (!name) {
        amendBase.value = lastBase;
        say('');
        return;
      }
      fileOption.textContent = `파일: ${name}`;
      if (!showAmend) {
        q<HTMLButtonElement>('[data-action="amend-marks"]').click();
        lastBase = amendBase.value;
        return;
      }
    }
    lastBase = amendBase.value;
    void refreshAmend(true);
  });
  /** 보정 표시를 새로 받아 그린다(켜 둔 동안 고칠 때마다). `announce` = 상태줄에 요약. */
  async function refreshAmend(announce: boolean) {
    if (!showAmend) return;
    const marks = await editorAmendmentMarks(fromOriginal(), fromFile()).catch(() => null);
    if (!marks) {
      showAmend = false;
      amendMarks = new Map();
      q<HTMLButtonElement>('[data-action="amend-marks"]').setAttribute('aria-pressed', 'false');
      for (const index of pages.keys()) redraw(index);
      if (fromFile()) {
        // 이 문서로는 아직 고른 파일이 없다(탭에 새 문서를 열었다) — 기준을 처음으로.
        amendBase.value = lastBase = '';
        say('견줄 파일을 다시 고르세요(보정 표시 옆 「다른 파일…」).');
      } else say('보정 표시는 최종본(.fin)으로 연 문서에서만 볼 수 있습니다.');
      return;
    }
    amendMarks = new Map(marks.paragraphs.map((mark) => [mark.id, mark]));
    for (const index of pages.keys()) redraw(index);
    paint();
    if (announce) {
      const issues = await editorClaimIssues().catch(() => []);
      say(amendSummary(marks, issues));
    }
  }
  function amendSummary(marks: AmendmentMarksDto, issues: CitationIssueDto[]): string {
    const parts = [
      marks.changed.length ? `바뀐 것: ${marks.changed.join(', ')}` : '',
      marks.added.length ? `새로 넣은 것: ${marks.added.join(', ')}` : '',
      marks.removed.length ? `지운 것: ${marks.removed.join(', ')}` : '',
      issues.length ? `청구항 인용 문제 ${issues.length}건(「보정서」를 누르면 목록)` : '',
    ].filter(Boolean);
    // 워드는 그림 바이트를 못 견준다 — 그림은 바뀐 것으로 세지 않는다.
    if (parts.length && amendBase.value === 'file' && /\.docx$/i.test(fileOption.textContent ?? '')) parts.push('워드와는 그림을 견주지 않습니다');
    return parts.length
      ? `보정 표시(${baseName()}) — ${parts.join(' · ')}`
      : fromOriginal()
        ? '보정 표시 — 원출원과 같습니다'
        : fromFile()
          ? `보정 표시 — ${baseName()}과(와) 같습니다`
          : '보정 표시 — 연 뒤 고친 것이 없습니다(원출원에 견주려면 옆에서 「원출원」)';
  }

  /** 표 칸 글(쪽 위 칸 편집) — 화면 판마다 바탕이 실어 준다. 모델 준비 전이면 칸을 누를 때 묻는다(`loadCell`). */
  const cellTexts = new Map<string, string>();

  /** `samePictures` = 글만 고쳤다(그림은 그대로 — 다시 받지 않는다). */
  function layout(next: EditorViewDto, keepScroll: boolean, samePictures = false) {
    const scroll = pagesRoot.scrollTop;
    // 쪽 상자를 새로 짓는데(keepScroll 거짓) 보기 객체가 다르면 다른 문서다(배율 바꿈은 같은 객체로 다시 짓는다).
    const newDocument = !keepScroll && view !== null && next !== view;
    const opening = view === null || newDocument;
    if (newDocument) {
      closeSource();
      resetAmendBase();
    }
    // 배율만 바꿔 다시 짓는 것이 아니면 칸 글 · 그림은 새 판에서 다시 받는다(배율일 땐 아직 보내지 않은 칸 글이 있을 수 있다).
    if (next !== view) {
      cellTexts.clear();
      for (const [id, text] of Object.entries(next.cells ?? {})) cellTexts.set(id, text);
      if (!samePictures) forgetPictures();
    }
    const edited = view !== null && !newDocument && next.revision !== view.revision;
    view = next;
    deskEmpty.hidden = true;
    const replaced = next.cp949_substitutions ?? [];
    if (replaced.length > 0) {
      const list = replaced.map((item) => `${item.from} → ${item.to || '(지움)'} (${item.count}곳)`).join(' · ');
      warn(`CP949 에 없는 글자를 바꿨습니다: ${list}`);
    }
    pages = new Map();
    observer.disconnect();
    // 쪽 수가 같으면 쪽 상자를 그대로 두고 새 쪽이 오면 바꿔 그린다(다시 굽고 빈 쪽이 깜박이지 않게).
    const hosts = pagesRoot.querySelectorAll<HTMLElement>('.nk-page');
    if (keepScroll && hosts.length === next.page_count) {
      for (const host of hosts) {
        host.dataset.drawn = '0';
        observer.observe(host);
      }
    } else {
      pagesRoot.replaceChildren();
      for (let index = 0; index < next.page_count; index += 1) {
        const page = document.createElement('div');
        page.className = 'nk-page';
        page.dataset.index = String(index);
        page.style.width = `${next.page_width * scale}px`;
        page.style.height = `${next.page_height * scale}px`;
        pagesRoot.append(page);
        observer.observe(page);
      }
    }
    if (keepScroll) pagesRoot.scrollTop = scroll;
    renderOutline(next);
    if (pinned.shown && !newDocument) pinned.render(next.paragraphs);
    else if (pinned.shown || pinnedWanted) showPinned();
    void refreshClaims(next);
    void refreshKeys(next);
    if (sourceSync.shown && !newDocument && next.revision !== sourceRevision) {
      sourceSync.invalidate();
      sourceAlign.touch();
    }
    if (opening) unsavedSince = 0;
    if (edited) unsavedSince ||= Date.now();
    armAutosave();
    say(
      `${next.title} · ${next.page_count}쪽${
        next.read_only ? ' · 읽기 전용(원본 보호) — 고치려면 「다른 이름으로 저장」으로 사본을 만드세요' : next.editable ? '' : ' · 보기 전용(이 서식은 고칠 수 없습니다)'
      }`,
    );
    enable();
    watchPreparing(next);
    void refreshAmend(false);
    syncLive(opening);
  }

  /** 앞 문서에 매인 것(그림 · 커서 · 고른 곳 · 찾기 결과)을 비운다 — 새 문서의 같은 id 문단에 남지 않게. */
  function forgetDocument() {
    forgetPictures();
    window.clearTimeout(commitTimer);
    dirtyId = null;
    caret = anchor = null;
    found = [];
    foundAt = -1;
    foundKey = '';
    foundView = null;
    setScope(null);
    leftNotes = [];
    leftButton.hidden = true;
  }

  /** 이 탭에 다른 문서를 처음부터 보인다(열기 · 불러오기 · 새로 만들기 · 이전 판이 다 이 길로 온다). */
  function showDocument(opened: EditorViewDto) {
    forgetDocument();
    layout(opened, false);
  }

  /** 문서 닫기 뒤: 쪽 · 구조 창 · 커서 · 찾기 결과를 비우고 처음 화면으로(단추는 다시 잠근다). */
  function clearDocument() {
    view = null;
    deskEmpty.hidden = false;
    pages = new Map();
    observer.disconnect();
    pagesRoot.replaceChildren();
    outlineRoot.replaceChildren();
    claimParents = {};
    planned = new Map();
    window.clearTimeout(autosaveTimer);
    closeSource();
    resetAmendBase();
    hidePinned();
    live.stop();
    liveStrip.hidden = true;
    forgetDocument();
    q<HTMLElement>('.find-bar').hidden = true;
    paint();
    enable();
    say('문서를 닫았습니다.');
  }

  /** 접어 둔 마디(경로 = 위 마디 이름들 — 다시 그려도 문단 id 와 달리 그대로다). */
  const collapsed = new Set<string>();

  /** 구조 창: 통특기 왼쪽 트리처럼 [−]/[+] 접기 · 책 아이콘 · 점선. 마디를 누르면 그 쪽으로. */
  function renderOutline(next: EditorViewDto) {
    const order = new Map(next.paragraphs.map((paragraph, index) => [paragraph.id, index]));
    outlineMarks = [];
    const build = (node: OutlineNode, path: string): HTMLLIElement => {
      const key = `${path}/${node.label}`;
      const item = document.createElement('li');
      item.classList.toggle('collapsed', collapsed.has(key));
      const row = document.createElement('div');
      row.className = 'tree-row';
      const twisty = document.createElement('button');
      twisty.type = 'button';
      twisty.className = 'tree-twisty';
      if (node.children.length) {
        twisty.textContent = collapsed.has(key) ? '+' : '−';
        twisty.setAttribute('aria-label', '접기 · 펴기');
        twisty.addEventListener('click', () => {
          if (collapsed.has(key)) collapsed.delete(key);
          else collapsed.add(key);
          item.classList.toggle('collapsed', collapsed.has(key));
          twisty.textContent = collapsed.has(key) ? '+' : '−';
        });
      } else twisty.classList.add('leaf');
      const label = document.createElement('button');
      label.type = 'button';
      label.className = node.id ? 'tree-label' : 'tree-label root';
      if (node.id) label.innerHTML = BOOK_ICON;
      label.append(node.label);
      if (node.note) {
        const note = document.createElement('span');
        note.className = 'tree-note';
        note.textContent = node.note;
        label.append(note);
      }
      label.addEventListener('mousedown', keepInputFocus);
      label.addEventListener('click', () => {
        if (node.id) goAndFocus(node.id);
        else pageHost(0)?.scrollIntoView();
      });
      if (node.id) outlineMarks.push({ index: order.get(node.id) ?? 0, label });
      row.append(twisty, label);
      item.append(row);
      if (node.children.length) {
        const list = document.createElement('ul');
        list.append(...node.children.map((child) => build(child, key)));
        item.append(list);
      }
      return item;
    };
    const tree = document.createElement('ul');
    tree.className = 'tree';
    tree.append(build(nestClaims(outlineTree(next.title, next.paragraphs), claimParents), ''));
    outlineRoot.replaceChildren(tree);
    outlineMarks.sort((a, b) => a.index - b.index);
    markCurrent(); // 청구항 나무만 새로 받아 다시 그릴 때(쪽은 그대로)
  }

  /** 청구항 나무(항 → 인용하는 앞 항) — 판이 바뀔 때마다 받아, 달라졌으면 개요를 다시 그린다. */
  let claimParents: Record<string, number[]> = {};
  let autosaveTimer = 0;
  let autosaveMs = AUTOSAVE_MS;
  /** 마지막 복구본(저장) 뒤 처음 고친 때(0 = 없다). */
  let unsavedSince = 0;
  /** 마지막 자동 저장에 걸린 시간 — 오래 걸리는 큰 문서는 덜 자주 한다. */
  let autosaveTook = 0;
  let autosaveFailed = false;
  /**
   * 자동 저장: 고칠 때마다 간격(기본 2분)을 다시 세어 손을 멈추면 복구본을 둔다(고친 것이 없으면 지운다). 쉬지 않고 치면 영영
   * 안 두게 되니, 마지막 복구본에서 `AUTOSAVE_CAP` 이 지나면 다음 짧은 쉼에 바로 둔다.
   */
  function armAutosave() {
    window.clearTimeout(autosaveTimer);
    if (!view?.editable) return;
    const cap = Math.max(autosaveMs, AUTOSAVE_CAP, autosaveTook * 20);
    const left = unsavedSince ? Math.max(AUTOSAVE_PAUSE, unsavedSince + cap - Date.now()) : autosaveMs;
    autosaveTimer = window.setTimeout(() => void autosave(), Math.min(autosaveMs, left));
  }
  async function autosave() {
    if (!view) return;
    // 치는 중이면 미룬다 — 복구본을 굽는 동안 바탕이 다음 고침을 못 받는다.
    if (composing || dirtyId || waiting > 0 || holding > 0) {
      autosaveTimer = window.setTimeout(() => void autosave(), AUTOSAVE_PAUSE);
      return;
    }
    const shown = view;
    const since = unsavedSince;
    const started = Date.now();
    try {
      await editorAutosave();
      autosaveFailed = false;
      autosaveTook = Date.now() - started;
      // 굽는 동안 더 고쳤으면 그때부터 다시 센다.
      if (unsavedSince === since) unsavedSince = view === shown ? 0 : started;
    } catch (error) {
      if (view === null) return;
      unsavedSince = started; // 안 되는 일을 쉴 때마다 되풀이하지 않고 한 간격 뒤에 다시 해 본다
      armAutosave();
      if (autosaveFailed) return;
      autosaveFailed = true; // 되풀이해 알리지 않는다(다음에 되면 다시 알린다)
      fail('자동 저장(복구본)', error);
    }
  }
  let settings: SettingsDto | null = null;
  async function refreshClaims(next: EditorViewDto) {
    const parents = await editorClaimParents().catch(() => ({}));
    if (view !== next || JSON.stringify(parents) === JSON.stringify(claimParents)) return;
    claimParents = parents;
    renderOutline(next);
  }

  /** 개요 마디(문서 차례) — 커서가 보이면 커서가 든 절을, 안 보이면 화면 맨 위 문단이 든 절을 강조한다
   *  (눌러 간 마디는 커서를 화면 가운데에 두므로, 맨 위 문단으로만 고르면 앞 절이 강조된다). */
  let outlineMarks: { index: number; label: HTMLElement }[] = [];
  function markCurrent() {
    const indexOf = (id: string | null | undefined) => (id ? view?.paragraphs.findIndex((paragraph) => paragraph.id === id) ?? -1 : -1);
    const atCaret = caretVisible() ? indexOf(caret?.paragraph) : -1;
    const at = atCaret >= 0 ? atCaret : indexOf(topParagraph());
    const current = at < 0 ? undefined : outlineMarks.filter((mark) => mark.index <= at).pop();
    for (const mark of outlineMarks) {
      const on = mark === current;
      if (on && !mark.label.classList.contains('current')) mark.label.scrollIntoView({ block: 'nearest' });
      mark.label.classList.toggle('current', on);
    }
  }
  let marking = 0;
  pagesRoot.addEventListener('scroll', () => {
    cancelAnimationFrame(marking);
    marking = requestAnimationFrame(() => {
      markCurrent();
      if (sourceSync.shown) sourceSync.followTop(topParagraph()); // 커서가 안 보이면 맨 위 문단의 원문 자리로
    });
  });

  // 고정 창: 아래 쪽과 같은 문서의 읽기 전용 두 번째 보기(맨 위에 청구범위) — 판이 바뀔 때마다 다시 그린다.
  const pinnedHost = q<HTMLElement>('.editor-pinned');
  const pinnedGrip = q<HTMLElement>('.pinned-grip');
  const pinnedButton = q<HTMLButtonElement>('[data-action="pinned"]');
  const pinned = createPinnedPane(pinnedHost, {
    go(id, withCaret) {
      if (withCaret) return goAndFocus(id);
      const page = view?.paragraph_pages[id];
      if (page !== undefined) pageHost(page)?.scrollIntoView({ block: 'start' });
    },
  });
  /** 고정 창을 켜 둘지 — 단추가 동기로 바꾼다(설정은 시작할 때 · 처음 받을 때만 씨앗). 저장이 끝나기 전에 온 판이 닫은 창을 다시 열지 않게. */
  let pinnedWanted = false;
  function showPinned() {
    if (!view) return;
    pinned.render(view.paragraphs);
    pinned.show(claimsStart(view.paragraphs));
    pinnedGrip.hidden = false;
    pinnedButton.setAttribute('aria-pressed', 'true');
  }
  function hidePinned() {
    pinned.hide();
    pinnedGrip.hidden = true;
    pinnedButton.setAttribute('aria-pressed', 'false');
  }
  const PINNED_MIN = 80;
  // 손잡이를 잡아도 입력 칸의 포커스가 빠지지 않게(한글 조합이 끝나지 않게) — 포커스 이동은 mousedown 의 기본 동작이다.
  pinnedGrip.addEventListener('mousedown', (event) => event.preventDefault());
  pinnedHost.addEventListener('mousedown', (event) => {
    if ((event.target as HTMLElement).closest('.pinned-body p[data-id]')) keepInputFocus(event);
  });
  pinnedGrip.addEventListener('pointerdown', (event) => {
    event.preventDefault();
    const startY = event.clientY;
    const startHeight = pinnedHost.offsetHeight;
    pinnedGrip.setPointerCapture?.(event.pointerId);
    const move = (at: PointerEvent) => {
      const height = Math.round(Math.min(Math.max(startHeight + at.clientY - startY, PINNED_MIN), window.innerHeight * 0.6));
      pinnedHost.style.height = `${height}px`;
    };
    const done = () => {
      pinnedGrip.removeEventListener('pointermove', move);
      pinnedGrip.removeEventListener('pointerup', done);
      pinnedGrip.removeEventListener('pointercancel', done);
      void saveSettings({ pinned_height: pinnedHost.offsetHeight });
    };
    pinnedGrip.addEventListener('pointermove', move);
    pinnedGrip.addEventListener('pointerup', done);
    pinnedGrip.addEventListener('pointercancel', done);
  });

  // 원문 창(문장 단위): 칠하기 · 양방향 이동 · 손 고정은 `source-sync.ts` — 여기는 머리 글 · 열고 닫기 · 다시 정렬만 잇는다.
  const sourcePane = q<HTMLElement>('.editor-source');
  const sourceHead = q<HTMLElement>('.source-head');
  /** 식별번호 없는 문서: 문단 id → 제출파일에서 매겨질 번호(「0001」). */
  let planned = new Map<string, string>();
  /** 역문 쪽 칠하기(원문 창이 정한다) — 쪽을 다시 그릴 때마다 다시 얹는다. */
  let targetMark: { range: { paragraph: string; start: number; end: number }; grade: 'sentence' | 'paragraph' } | null = null;
  function drawTargetMark(only?: HTMLElement) {
    for (const mark of pagesRoot.querySelectorAll('.nk-src')) if (!only || only.contains(mark)) mark.remove();
    if (!targetMark) return;
    const { range, grade } = targetMark;
    for (const box of selectionBoxes(caretLines(pages), range.paragraph, range.start, range.end)) {
      const host = pageHost(box.page);
      if (host && (!only || host === only)) overlay(host, `nk-src ${grade}`, box.x, box.top, box.width);
    }
  }
  let sourceInfo: { name: string; pdf: string } | null = null;
  /** 마지막으로 그린 정렬의 판 번호 — 화면 판이 이와 다르면 고친 것이다. */
  let sourceRevision = 0;
  const headButton = (label: string, action: () => void) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = label;
    button.addEventListener('click', action);
    return button;
  };
  let unpinArmed = 0;
  function drawHead(a: AlignmentDto) {
    // 확인 상태는 머리(단추)와 함께 산다 — 다시 그리면 처음으로 돌아간다.
    window.clearTimeout(unpinArmed);
    unpinArmed = 0;
    sourceRevision = a.revision;
    if (!sourceInfo) return;
    const sentence = a.pairs.filter((pair) => pair.grade === 'sentence').length;
    const only = a.pairs.length - sentence;
    const title = document.createElement('span');
    title.className = 'source-title';
    const dropped = a.dropped_pins.length;
    title.textContent = `${sourceInfo.name} · 문장 짝 ${sentence} · 문단만 ${only} · 손 고정 ${a.pins - dropped}${dropped ? `(적용 안 됨 ${dropped})` : ''}${a.number_mismatches.length ? ` · 수 다름 ${a.number_mismatches.length}` : ''}`;
    const unpin = headButton('손 고정 지우기', () => {
      // 확인: 처음 누르면 한 번 더 누르라고 바꾸고, 4초 안에 다시 누르면 지운다.
      if (!unpinArmed) {
        unpin.textContent = '한 번 더 누르면 지웁니다';
        unpinArmed = window.setTimeout(() => {
          unpinArmed = 0;
          unpin.textContent = '손 고정 지우기';
        }, 4000);
        return;
      }
      window.clearTimeout(unpinArmed);
      unpinArmed = 0;
      void editorSourceUnpinAll()
        .then((next) => sourceSync.update(next))
        .catch((error) => fail('손 고정 지우기', error));
    });
    sourceHead.replaceChildren(
      title,
      ...(sourceInfo.pdf ? [Object.assign(document.createElement('span'), { className: 'source-warn', textContent: sourceInfo.pdf })] : []),
      headButton('다른 원문…', () => void showSource(editorSourcePick)),
      unpin,
    );
  }
  const sourceSync = createSourceSync({
    pane: q<HTMLElement>('.source-body'),
    keepFocus: keepInputFocus,
    caret: () => caret,
    go: (paragraph, offset) => goAndFocus(paragraph, offset),
    markTarget(range, grade) {
      targetMark = range ? { range, grade } : null;
      drawTargetMark();
    },
    pin: editorSourcePin,
    say,
    fail,
    revision: () => view?.revision ?? 0,
    resync: () => sourceAlign.touch(),
    paragraphs: () => view?.paragraphs.map((paragraph) => paragraph.id) ?? [],
    caretVisible,
    changed: drawHead,
    async menu(items) {
      const menu = await Menu.new({ items });
      await menu.popup();
    },
  });
  /** 판이 바뀌면 지금 문단으로 다시 정렬 — 정렬을 뜬 때의 판이 화면 판과 다르면 버리고 다시 받는다. */
  const sourceAlign = createRevisionedFetch<AlignmentDto>({
    fetch: () => (root.isConnected ? editorSourceAlign() : Promise.reject(new Error('닫힌 편집기'))),
    revision: () => view?.revision ?? 0,
    // 아직 보내지 않은 글(dirtyId)이 있으면 이 정렬은 곧 낡는다 — 적용을 미루고 다시 받는다(최대 0.4초 밀린 강조를 그리지 않는다).
    apply: (next) => (dirtyId ? sourceAlign.touch() : sourceSync.update(next)),
    delayMs: 600,
  });
  /** 커서 줄이 지금 쪽 칸(스크롤 창) 안에 보이는가. */
  function caretVisible(): boolean {
    if (!caret) return false;
    const point = caretPoint(caretLines(pages), caret);
    const host = point && pageHost(point.page);
    if (!point || !host) return false;
    const box = pagesRoot.getBoundingClientRect();
    const top = host.getBoundingClientRect().top + point.top * scale;
    return top >= box.top && top <= box.bottom;
  }
  function closeSource() {
    window.clearTimeout(unpinArmed);
    unpinArmed = 0;
    if (sourceSync.shown) void editorSourceClose().catch(() => {}); // 문서가 닫히거나 바뀌면 Rust 도 비우니 실패는 무시
    sourceSync.close();
    sourceAlign.stop();
    sourceInfo = null;
    sourcePane.hidden = true;
    sourceHead.replaceChildren();
    root.classList.remove('with-source');
    sourceLoading += 1; // 읽는 중이던 원문은 버린다
  }
  /** 식별번호 없는 문서는 매겨질 번호를 쪽 왼쪽에 흐리게 — 판이 바뀔 때마다 문단 짝 이름을 다시 받는다. */
  async function refreshKeys(next: EditorViewDto) {
    const keys = await editorParagraphKeys().catch(() => []);
    if (view !== next) return;
    const numbered = next.paragraphs.some((paragraph) => paragraph.number);
    const nextPlanned = new Map<string, string>();
    if (!numbered) {
      keys.forEach((key, at) => {
        const paragraph = next.paragraphs[at];
        if (paragraph && key?.startsWith('p:')) nextPlanned.set(paragraph.id, key.slice(2));
      });
    }
    const changed = JSON.stringify([...nextPlanned]) !== JSON.stringify([...planned]);
    planned = nextPlanned;
    if (changed) for (const index of pages.keys()) redraw(index);
  }
  let sourceLoading = 0;
  let loadsPending = 0;
  /** 쪽 위에서 친 글 — 정렬 범위가 어긋나니 칠한 것을 거두고 다시 정렬을 예약한다. */
  function editedSource() {
    if (!sourceSync.shown) return;
    sourceSync.invalidate();
    sourceAlign.touch();
  }

  // 고침은 줄을 세워 차례로 보낸다 — 처리 중에 누른 단추도 버리지 않는다(앞 고침이 끝나면 이어서).
  let queue: Promise<boolean> = Promise.resolve(true);
  let waiting = 0;
  const busy = () => {
    root.classList.toggle('busy', waiting > 0);
    if (waiting > 1) say(`처리 중 · 대기 ${waiting - 1}`);
  };
  /**
   * 고침 하나를 줄 세운다(되었으면 참). `apply` 가 거짓이면 받은 보기를 버린다(다시 굽는 동안 쪽 위에서 더 친 글이 있다 — 다음
   * 굽기가 그린다). 키를 붙들지 않으니 친 글을 보내는 `commit` 만 바로 부르고, 나머지는 `structural` · `exclusive` 로 부른다.
   */
  function run(
    label: string,
    action: () => Promise<EditorViewDto>,
    { apply = () => true, samePictures = false }: { apply?: () => boolean; samePictures?: boolean } = {},
  ): Promise<boolean> {
    waiting += 1;
    busy();
    const job = queue.then(async () => {
      say(`${label} 중…${waiting > 1 ? ` · 대기 ${waiting - 1}` : ''}`);
      try {
        const next = await action();
        if (apply()) layout(next, true, samePictures);
        else if (waiting <= 1) say('');
        return true;
      } catch (error) {
        fail(`${label}`, error);
        return false;
      } finally {
        waiting -= 1;
        busy();
      }
    });
    queue = job;
    return job;
  }

  // 큰 문서는 편집 모델을 뒤에서 만든다 — 다 될 때까지 상태를 알리고 2초마다 묻는다.
  let preparingTimer = 0;
  function watchPreparing(next: EditorViewDto) {
    window.clearTimeout(preparingTimer);
    if (!next.preparing) return;
    say(`${next.title} · ${next.page_count}쪽 · 편집 준비 중(큰 문서는 수십 초) — 그동안 보기·찾기는 됩니다`);
    preparingTimer = window.setTimeout(async () => {
      const shown = view;
      const typed = edits;
      try {
        const latest = await editorView();
        if (view !== shown) return; // 묻는 사이 다른 판 · 다른 문서가 그려졌다
        if (!latest.preparing) {
          // 그사이 친 글은 아직 화면에만 있다 — 받은 보기로 덮으면 사라진다(그 글을 보내면 새 보기가 온다).
          if (edits === typed && !dirtyId && waiting === 0) view = { ...latest };
          say(`${latest.title} · ${latest.page_count}쪽 · 편집 준비 끝`);
        } else watchPreparing(latest);
      } catch {
        // 문서를 닫았다.
      }
    }, 2000);
  }

  // ── 쪽 위 편집(WYSIWYG) ────────────────────────────────────
  // 쪽 그림이 곧 편집 화면이다. 커서 · 고른 구간은 쪽 계획의 글자 경계(`stops`)로 그리고, 키 입력은 숨은 입력 칸
  // (한글 조합 포함)으로 받는다. 친 글은 그 자리에서 바로 보이게 임시로 끼우고(줄은 안 흘린다), 0.4초 쉬면
  // 문단을 다시 굽어 통특기 줄나눔으로 바로잡는다. 문단 나누기 · 붙이기 · 서식은 다시 굽기를 기다리고,
  // 그동안 누른 키는 버리지 않고 뒤에 이어 처리한다.
  const input = q<HTMLTextAreaElement>('.caret-input');
  /** 키를 다시 문서로 — 창 · 메뉴 · 찾기 막대를 닫은 뒤. */
  const focusDocument = () => input.focus({ preventScroll: true });
  let caret: Caret | null = null;
  /** 고른 구간의 다른 끝(같은 문단). 커서와 같으면 고른 것이 없다. */
  let anchor: Caret | null = null;
  let goalX: number | null = null;
  let composing = false;
  let reveal = false;
  /** 다음 커서 보이기의 자리(가기는 화면 가운데로 · 평소 입력은 가장 가까이). */
  let revealBlock: ScrollLogicalPosition = 'nearest';
  /** 다시 굽지 않은 글 고침이 있는 문단 · 임시 고침 수(다시 굽는 동안 더 쳤는가). */
  let dirtyId: string | null = null;
  let edits = 0;
  let commitTimer = 0;
  let holding = 0;
  const backlog: (() => void)[] = [];

  const paragraphOf = (id: string) => view?.paragraphs.find((item) => item.id === id);
  const charsOf = (id: string) => Array.from((isCell(id) ? cellTexts.get(id) : paragraphOf(id)?.text) ?? '');
  /** 앞뒤 문단(표 칸은 칸 밖으로 안 나간다 — 가장자리에서 멈춘다). */
  const neighbour = (id: string, step: -1 | 1) => {
    if (isCell(id)) return null;
    const list = view?.paragraphs ?? [];
    return list[list.findIndex((item) => item.id === id) + step]?.id ?? null;
  };
  const order = (id: string) => (view?.paragraphs ?? []).findIndex((item) => item.id === id);
  /** 고른 구간(문단 차례대로 from → to · 여러 문단에 걸칠 수 있다). 고른 것이 없으면 null. */
  const span = (): { from: Caret; to: Caret } | null => {
    if (!caret || !anchor) return null;
    const [a, c] = [order(anchor.paragraph), order(caret.paragraph)];
    if (a === c && anchor.offset === caret.offset) return null;
    return a < c || (a === c && anchor.offset < caret.offset) ? { from: anchor, to: caret } : { from: caret, to: anchor };
  };
  /** 고른 구간을 문단마다 [id, start, end) 로. */
  const pieces = (selection: { from: Caret; to: Caret }): [string, number, number][] => {
    if (selection.from.paragraph === selection.to.paragraph) {
      return [[selection.from.paragraph, selection.from.offset, selection.to.offset]];
    }
    const list = (view?.paragraphs ?? []).slice(order(selection.from.paragraph), order(selection.to.paragraph) + 1);
    return list.map((item, k) => [
      item.id,
      k === 0 ? selection.from.offset : 0,
      k === list.length - 1 ? selection.to.offset : charsOf(item.id).length,
    ]);
  };
  /** 문단 단위 고침(정렬 · 들여쓰기)이 걸릴 문단: 고른 구간에 걸친 문단 전부 · 없으면 커서 문단. */
  const chosenParagraphs = (): string[] => {
    const whole = span();
    return whole ? pieces(whole).map(([id]) => id) : caret ? [caret.paragraph] : [];
  };
  /** 한 문단 안의 고른 구간 [a, b). 여러 문단에 걸치면 null. */
  const range = (): [number, number] | null => {
    const selection = span();
    return selection && selection.from.paragraph === selection.to.paragraph
      ? [selection.from.offset, selection.to.offset]
      : null;
  };
  const pageHost = (index: number) => pagesRoot.querySelector<HTMLElement>(`.nk-page[data-index="${index}"]`);
  /** 그 문단으로 가서 커서를 둔다(쪽을 먼저 보여 그리게 한 뒤 커서 줄을 화면 가운데로). */
  function jumpTo(id: string, offset = 0, extend = false) {
    const page = view?.paragraph_pages[id];
    if (page !== undefined) pageHost(page)?.scrollIntoView({ block: 'start' });
    revealBlock = 'center';
    place({ paragraph: id, offset }, extend);
  }
  /** 옆 창(구조 · 고정 · 원문)에서 눌러 커서를 옮길 때(셋 다 이 관문): 표제를 누르면 표제 뒤 첫 본문 문단으로(`landingOf`) ·
   *  입력 포커스를 숨은 입력 칸으로 돌려 바로 이어 칠 수 있게(쪽을 누를 때의 mousedown 처럼). */
  function goAndFocus(id: string, offset = 0) {
    const land = landingOf(view?.paragraphs ?? [], id, offset);
    jumpTo(land.paragraph, land.offset);
    focusDocument();
  }
  /**
   * 옆 창 마디 · 문단을 누르는 mousedown: 기본 동작(포커스를 입력 칸 밖으로)을 막는다. 막지 않으면 눌러 가기마다 입력 칸이
   * blur → 다시 focus 되고, WKWebView 는 이 포커스 왕복 직후 첫 키를 조합 없이 넣을 수 있다(첫 글자 「ㅇㅣ」 쪼개짐).
   * 쪽 · 고정 창 손잡이와 같은 방식. 왼쪽 단추만(우클릭 메뉴는 그대로).
   */
  function keepInputFocus(event: MouseEvent) {
    if (event.button === 0) event.preventDefault();
  }
  /** 화면 맨 위에 보이는 문단(그린 쪽의 줄 자리로 · 못 정하면 `null`). */
  function topParagraph(): string | null {
    const top = pagesRoot.getBoundingClientRect().top;
    for (const host of pagesRoot.querySelectorAll<HTMLElement>('.nk-page')) {
      const box = host.getBoundingClientRect();
      if (box.bottom <= top) continue;
      const lines = pages.get(Number(host.dataset.index))?.lines.filter((line) => line.paragraph) ?? [];
      const line = lines.find((each) => box.top + each.top * scale >= top) ?? lines[lines.length - 1];
      return line?.paragraph ?? null;
    }
    return null;
  }
  const act = (job: () => void) => (holding > 0 ? backlog.push(job) : job());
  /** 모아 둔 키를 차례로 처리한다(처리하다 다시 기다리게 되면 거기서 멈춘다). */
  const flush = () => {
    while (holding === 0 && backlog.length > 0) backlog.shift()!();
  };

  function overlay(host: HTMLElement, className: string, x: number, top: number, width: number) {
    const element = document.createElement('div');
    element.className = className;
    element.style.left = `${x * scale}px`;
    element.style.top = `${(top - 1) * scale}px`;
    element.style.height = `${14 * scale}px`;
    if (width) element.style.width = `${width * scale}px`;
    host.append(element);
    return element;
  }

  /** 커서 · 고른 구간 · 조합 중인 글을 다시 그린다. */
  function paint() {
    paintCaret();
    markCurrent(); // 구조 창 강조도 커서를 따라온다
    if (sourceSync.shown) sourceSync.follow(); // 커서가 어디로 가든 원문 창이 따라온다
  }
  function paintCaret() {
    for (const element of pagesRoot.querySelectorAll('.nk-caret, .nk-sel, .nk-compose')) element.remove();
    if (!caret) return;
    const lines = caretLines(pages);
    const selection = span();
    for (const [id, a, b] of selection ? pieces(selection) : []) {
      for (const box of selectionBoxes(lines, id, a, b)) {
        const host = pageHost(box.page);
        if (host) overlay(host, 'nk-sel', box.x, box.top, box.width);
      }
    }
    const point = caretPoint(lines, caret);
    const host = point && pageHost(point.page);
    if (!point || !host) return;
    const mark = overlay(host, 'nk-caret', point.x, point.top, 0);
    if (composing && input.value) {
      const compose = overlay(host, 'nk-compose', point.x, point.top, 0);
      compose.textContent = input.value;
      compose.style.fontSize = `${12 * scale}px`;
    }
    const rect = mark.getBoundingClientRect();
    input.style.left = `${rect.left}px`;
    input.style.top = `${rect.top}px`;
    if (reveal) {
      reveal = false;
      mark.scrollIntoView({ block: revealBlock });
      revealBlock = 'nearest';
    }
  }

  function redraw(index: number) {
    const host = pageHost(index);
    const page = pages.get(index);
    if (host && page && host.dataset.drawn === '1') {
      host.replaceChildren(renderPage(page, scale, (code) => images.get(code) ?? null));
      drawNumbers(host, page);
      drawMarks(host, page);
      drawAmendMarks(host, page);
      drawTargetMark(host);
    }
  }

  function place(next: Caret, extend: boolean, keepGoal = false) {
    if (dirtyId && dirtyId !== next.paragraph) void commit();
    // 고르기는 한 칸 안에서만(칸과 다른 칸 · 본문을 잇지 않는다).
    const crosses = anchor && anchor.paragraph !== next.paragraph && (isCell(anchor.paragraph) || isCell(next.paragraph));
    if (!extend || !anchor || crosses) anchor = next;
    caret = next;
    if (!keepGoal) goalX = null;
    reveal = true;
    paint();
  }

  function canEdit(): boolean {
    if (!view?.editable) {
      say(view?.read_only ? '읽기 전용으로 연 문서입니다 — 고치려면 「다른 이름으로 저장」으로 사본을 만드세요.' : '이 서식은 보기 전용입니다.');
      return false;
    }
    return true;
  }

  function schedule() {
    window.clearTimeout(commitTimer);
    commitTimer = window.setTimeout(() => void commit(), 400);
  }

  /** 그림이 없는 문단 · 칸인가(그 글을 고쳐도 문서의 그림 차례가 그대로다). */
  const textOnly = (id: string) => (isCell(id) ? !charsOf(id).includes('_') : !paragraphOf(id)?.has_objects);

  /** 쪽 위에서 친 글을 문단 고침으로 보낸다(다시 굽기). 고칠 것이 없으면 앞 고침이 끝나기만 기다린다. 바탕이 거절했으면 거짓. */
  function commit(): Promise<boolean> {
    window.clearTimeout(commitTimer);
    if (!dirtyId) return waiting > 0 ? queue : Promise.resolve(true);
    const id = dirtyId;
    const text = charsOf(id).join('');
    dirtyId = null;
    const sent = edits;
    const samePictures = textOnly(id);
    return run(
      '고치기',
      async () => {
        try {
          return await (isCell(id) ? editorReplaceCellText(id, text) : editorReplaceText(id, text));
        } catch (error) {
          // 바탕이 거절하면(통특기에 없는 글자 등) 화면을 바탕 판으로 되돌린다 — 안 그러면 친 글이 남아 그 문단 고침이 계속 실패한다.
          dirtyId = null;
          layout(await editorView(), true);
          // 커서는 빠진 글자 수만큼 물러난다.
          if (caret?.paragraph === id) {
            const length = charsOf(id).length;
            const removed = Array.from(text).length - length;
            caret = { paragraph: id, offset: Math.max(0, Math.min(length, caret.offset - removed)) };
            anchor = caret;
          }
          throw error;
        }
      },
      { apply: () => edits === sent && !dirtyId, samePictures },
    );
  }

  /**
   * 친 글을 남김없이 보낸다(저장 · 닫기 · 내보내기 앞): 조합 중인 글자를 끝내고, 모아 둔 키와 글자 확인까지 끝나기를 기다린다.
   * 거절된 글이 있으면 거짓 — 화면에서 빠진 글이 있으니 제출파일을 그대로 만들면 안 된다.
   */
  async function settle(): Promise<boolean> {
    if (composing) {
      const ended = new Promise((done) => input.addEventListener('compositionend', done, { once: true }));
      input.blur();
      await Promise.race([ended, new Promise((done) => window.setTimeout(done, 200))]);
      focusDocument();
    }
    let sent = await commit();
    while (holding > 0 || dirtyId || waiting > 0) {
      await new Promise((done) => window.setTimeout(done, 20));
      sent = (await commit()) && sent;
    }
    return sent;
  }

  /** 지금 화면에서 집은 자리를 나중 판에서 찾아 주는 함수 — 문단 id 는 차례라, 그사이 앞에서 문단이 늘거나 줄면 옆 문단을 가리킨다. */
  function track(): (at: Caret) => Caret {
    const from = view;
    return (at) => (from && view && from !== view ? carry(from.paragraphs, view.paragraphs, at) : at);
  }

  /** 문단 차례가 바뀌는 고침(나누기 · 붙이기)과 서식: 친 글을 먼저 보내고, 끝날 때까지 키를 모았다가 이어 처리한다. */
  async function structural(label: string, action: () => Promise<{ next: EditorViewDto; caret: Caret | null }>) {
    holding += 1;
    try {
      // 앞서 친 글이 거절되면 문단 글이 되돌아가 자리가 어긋난다 — 이어 하지 않는다(까닭은 보였다).
      if (!(await commit())) return;
      const here = track();
      let after: Caret | null = null;
      const done = await run(label, async () => {
        const result = await action();
        after = result.caret;
        return result.next;
      });
      if (done) {
        caret = after ?? (caret && here(caret));
        anchor = after ?? (anchor && here(anchor));
      }
      reveal = true;
      paint();
    } finally {
      holding -= 1;
      flush();
    }
  }

  /**
   * 커서와 보던 자리를 그대로 두는 고침(바꾸기 · 그림 크기 · 번호 매기기 …): 친 글을 먼저 보내고 끝날 때까지 키를 모은다. 그냥
   * `run` 하면 그동안 친 글이 새 판에 덮이거나, 차례가 밀린 옆 문단을 덮는다. `after` = 모아 둔 키를 잇기 앞에 할 일.
   */
  async function exclusive(label: string, action: () => Promise<EditorViewDto>, after?: () => void): Promise<boolean> {
    holding += 1;
    try {
      if (!(await commit())) return false;
      const here = track();
      const done = await run(label, action);
      if (done) {
        caret &&= here(caret);
        anchor &&= here(anchor);
        after?.();
        paint();
      }
      return done;
    } finally {
      holding -= 1;
      flush();
    }
  }

  function setText(id: string, chars: string[]) {
    if (dirtyId && dirtyId !== id) void commit(); // 보내지 않은 다른 문단의 글을 잊지 않게
    if (isCell(id)) {
      cellTexts.set(id, chars.join(''));
      dirtyId = id;
      edits += 1;
      editedSource();
      return;
    }
    const paragraph = paragraphOf(id);
    if (!paragraph) return;
    paragraph.text = chars.join('');
    dirtyId = id;
    edits += 1;
    editedSource();
  }

  function deleteRange(a: number, b: number) {
    if (!caret || a >= b) return;
    const id = caret.paragraph;
    const chars = charsOf(id);
    chars.splice(a, b - a);
    setText(id, chars);
    const page = previewDelete(pages, id, a, b);
    if (page !== null) redraw(page);
    caret = { paragraph: id, offset: a };
    anchor = caret;
    if (page === null) void commit();
    else schedule();
  }

  /** 고른 것을 지운다. 여러 문단이면 다시 굽기 한 번(되돌리기 한 번) — 표 · 표제가 걸리면 백엔드가 거부한다. */
  function deleteSelection() {
    const selection = span();
    if (!selection || !canEdit()) return;
    const { from, to } = selection;
    if (from.paragraph === to.paragraph) return deleteRange(from.offset, to.offset);
    void structural('지우기', async () => ({
      next: await editorDeleteRange(from.paragraph, from.offset, to.paragraph, to.offset),
      caret: from,
    }));
  }

  /** 친 · 붙여넣은 글에 CP949(HLT) 밖 글자가 있으면 확인 표를 거쳐 넣는다(그동안 키는 모아 둔다) · 취소면 버린다. */
  /** `insert` 는 고른 바꿈을 받는다(서식째 붙여넣기는 런마다 건다). */
  function insertReviewed(text: string, insert = (fix: (value: string) => string) => insertText(fix(text))) {
    if (!CP949_SUSPECT.test(text) || !canEdit()) return insert((value) => value);
    holding += 1;
    void (async () => {
      let fix: ((value: string) => string) | null = (value) => value;
      try {
        const findings = await editorCp949Scan(text);
        if (findings.length > 0) {
          const choices = await reviewCp949(root, findings, '입력한 글');
          fix = choices && ((value) => Array.from(value, (ch) => choices[ch] ?? ch).join(''));
        }
      } catch (error) {
        fail('글자 확인', error);
        fix = null;
      } finally {
        holding -= 1;
        focusDocument();
        if (fix) insert(fix);
        flush();
      }
    })();
  }

  function insertText(text: string) {
    if (!caret || !text || !canEdit()) return;
    if (span() && !range()) {
      // 여러 문단 덮어 치기: 지우기가 끝난 뒤 그 자리에 친다(그동안 키는 모아 둔다).
      // 지우기가 거부되면(표제 · 표) 고른 것이 남는다 — 그때는 친 글을 버린다(다시 지우기를 되풀이하지 않게).
      deleteSelection();
      return act(() => {
        if (!span() || range()) insertText(text);
      });
    }
    if (isCell(caret.paragraph)) {
      if (!cellTexts.has(caret.paragraph)) return say('표 칸 글을 읽는 중입니다 — 잠시 뒤 다시 치세요.');
      if (text.includes('\n')) return say('표 칸 글은 한 줄입니다(다음 칸은 Tab).');
    }
    const selection = range();
    if (selection) deleteRange(...selection);
    const id = caret.paragraph;
    const chars = charsOf(id);
    const added = Array.from(text);
    if (text.includes('\n')) {
      // 문단 나누기(엔터 · 여러 줄 붙여넣기): 새 문단 차례는 다시 굽고 나서 안다.
      chars.splice(caret.offset, 0, ...added);
      const pieces = chars.join('').split('\n');
      const tail = Array.from(text.split('\n').at(-1)!).length;
      void structural('문단 나누기', async () => {
        const next = await editorReplaceText(id, chars.join(''));
        const index = next.paragraphs.findIndex((item) => item.id === id) + pieces.length - 1;
        const target = next.paragraphs[index];
        return { next, caret: target ? { paragraph: target.id, offset: tail } : null };
      });
      return;
    }
    chars.splice(caret.offset, 0, ...added);
    setText(id, chars);
    const page = previewInsert(pages, caret, text);
    if (page !== null) redraw(page);
    caret = { paragraph: id, offset: caret.offset + added.length };
    anchor = caret;
    reveal = true;
    paint();
    schedule();
  }

  /** 서식째 붙여넣기(워드 · 서안 복사): 고른 것을 지우고 커서 자리에 런들을 넣는다(다시 굽기 한 번 · 되돌리기 한 번). */
  function pasteFormatted(runs: [string, CharacterFormatDto[]][]) {
    if (!caret || !canEdit()) return;
    if (span() && !range()) {
      deleteSelection();
      return act(() => {
        if (!span() || range()) pasteFormatted(runs);
      });
    }
    const selection = range();
    if (selection) deleteRange(...selection);
    const { paragraph: id, offset } = caret;
    const lines = runs.map(([value]) => value).join('').split('\n');
    const tail = Array.from(lines.at(-1)!).length;
    void structural('붙여넣기', async () => {
      const next = await editorPasteFormatted(id, offset, runs);
      const target = next.paragraphs[next.paragraphs.findIndex((item) => item.id === id) + lines.length - 1];
      return { next, caret: target ? { paragraph: target.id, offset: lines.length > 1 ? tail : offset + tail } : null };
    });
  }

  /** 강제 쪽나눔: 고른 것을 지우고 커서 자리에서 나눈다 — 뒤 조각이 새 쪽 첫머리(다시 굽기 한 번 · 되돌리기 한 번). */
  function pageBreak() {
    if (!caret || !canEdit()) return;
    if (isCell(caret.paragraph)) return say('표 칸에서는 쪽을 나눌 수 없습니다.');
    if (span() && !range()) return say('쪽나눔: 여러 문단을 고른 채로는 못 나눕니다.');
    const selection = range();
    if (selection) deleteRange(...selection);
    const id = caret.paragraph;
    const chars = charsOf(id);
    chars.splice(caret.offset, 0, '\n');
    void structural('쪽나눔', async () => {
      const next = await editorReplaceTextPageBreak(id, chars.join(''));
      const target = next.paragraphs[next.paragraphs.findIndex((item) => item.id === id) + 1];
      return { next, caret: target ? { paragraph: target.id, offset: 0 } : null };
    });
  }

  /** 문단 첫머리 Backspace(앞 문단에 붙이기) · 끝 Delete(뒤 문단을 붙이기). */
  function merge(into: string, from: string) {
    if (!canEdit()) return;
    const offset = charsOf(into).length;
    void structural('문단 붙이기', async () => ({
      next: await editorMergeParagraph(from),
      caret: { paragraph: into, offset },
    }));
  }

  /** 커서에서 한 단위(글자 · 낱말 · 줄) 앞 · 뒤 자리. 문단 가장자리면 앞 · 뒤 문단으로 넘어간다(표 칸은 안 넘어간다). */
  function stepFrom(at: Caret, step: -1 | 1, unit: MoveUnit): Caret {
    if (unit === 'line') return lineEdge(caretLines(pages), at, step > 0);
    const chars = charsOf(at.paragraph);
    if (step < 0 ? at.offset > 0 : at.offset < chars.length) {
      return { ...at, offset: unit === 'word' ? wordEdge(chars, at.offset, step, isWindows()) : at.offset + step };
    }
    const other = neighbour(at.paragraph, step);
    return other ? { paragraph: other, offset: step < 0 ? charsOf(other).length : 0 } : at;
  }

  /** 문서 처음 · 끝으로(그 쪽을 먼저 보여 그리게 한다). */
  function documentEdge(end: boolean, extend: boolean) {
    const id = view?.paragraphs.at(end ? -1 : 0)?.id;
    if (id) jumpTo(id, end ? charsOf(id).length : 0, extend);
  }

  function key(name: string, shift: boolean, unit: MoveUnit = 'char') {
    if (!caret) return;
    const selection = span();
    const lines = caretLines(pages);
    switch (name) {
      case 'ArrowLeft':
      case 'ArrowRight': {
        const step = name === 'ArrowLeft' ? -1 : 1;
        if (selection && !shift && unit === 'char') return place(step < 0 ? selection.from : selection.to, false);
        return place(stepFrom(caret, step, unit), shift);
      }
      case 'ArrowUp':
      case 'ArrowDown': {
        if (unit === 'document') return documentEdge(name === 'ArrowDown', shift);
        goalX ??= caretPoint(lines, caret)?.x ?? 0;
        return place(vertical(lines, caret, name === 'ArrowUp' ? -1 : 1, goalX), shift, true);
      }
      case 'Home':
      case 'End':
        if (unit === 'document') return documentEdge(name === 'End', shift);
        return place(lineEdge(lines, caret, name === 'End'), shift);
      case 'PageUp':
      case 'PageDown':
        // 화면만 한 쪽 넘긴다(커서는 그대로 — 다시 치면 커서로 돌아온다). 한 줄쯤 겹쳐 읽던 자리를 잃지 않게.
        reveal = false;
        pagesRoot.scrollTop += (name === 'PageUp' ? -1 : 1) * Math.max(40, pagesRoot.clientHeight - 40);
        return;
      case 'Backspace':
      case 'Delete': {
        if (!canEdit()) return;
        if (selection) return deleteSelection();
        const step = name === 'Backspace' ? -1 : 1;
        const to = stepFrom(caret, step, unit);
        if (to.paragraph === caret.paragraph) return deleteRange(Math.min(caret.offset, to.offset), Math.max(caret.offset, to.offset));
        return step < 0 ? merge(to.paragraph, caret.paragraph) : merge(caret.paragraph, to.paragraph);
      }
      case 'Enter':
        return insertText('\n');
      case 'Escape':
        anchor = caret;
        return paint();
    }
  }

  /** 문단에만 되는 일(정렬 · 들여쓰기 · 식별항목 · 표 · 수식 넣기)을 표 칸에서 부르면 알리고 멈춘다. */
  function inCell(id: string | null | undefined): boolean {
    if (!id || !isCell(id)) return false;
    say('표 칸에서는 안 됩니다 — 표 밖 문단을 누르세요.');
    return true;
  }

  /** 표 칸에서 Tab · Shift+Tab: 쪽 차례로 다음 · 앞 칸 처음. */
  function nextCell(step: -1 | 1) {
    if (!caret) return;
    const cells = [...new Set(caretLines(pages).map((item) => item.line.cell).filter((id): id is string => Boolean(id)))];
    const target = cells[cells.indexOf(caret.paragraph) + step];
    if (target) void enterCell({ paragraph: target, offset: 0 }, false);
  }

  /** 칸에 커서를 둔다 — 칸 글이 아직 없으면(모델 준비 전) 먼저 묻는다. */
  async function enterCell(next: Caret, extend: boolean) {
    if (!cellTexts.has(next.paragraph)) {
      try {
        cellTexts.set(next.paragraph, await editorCellText(next.paragraph));
      } catch (error) {
        fail('칸 읽기', error);
        return;
      }
    }
    place(next, extend);
  }

  const caretUnder = (target: EventTarget | null, x: number, y: number): Caret | null => {
    // 창 밖으로 끌면 대상이 문서 자체다.
    const host = target instanceof Element ? target.closest<HTMLElement>('.nk-page') : null;
    if (!host) return null;
    const box = host.getBoundingClientRect();
    return hit(caretLines(pages), Number(host.dataset.index), (x - box.left) / scale, (y - box.top) / scale);
  };
  const pointCaret = (event: MouseEvent) => caretUnder(event.target, event.clientX, event.clientY);
  let dragging = false;
  pagesRoot.addEventListener('mousedown', (event) => {
    if (event.button !== 0 || !view) return;
    if ((event.target as HTMLElement).closest('.nk-image-handle')) return;
    clearPicture();
    const picture = pictureAt(event);
    if (picture && view.editable) {
      event.preventDefault();
      return selectPicture(picture);
    }
    const next = pointCaret(event);
    if (!next) return;
    event.preventDefault();
    const shift = event.shiftKey;
    const here = track();
    act(() => (isCell(next.paragraph) && !cellTexts.has(next.paragraph) ? void enterCell(next, shift) : place(here(next), shift)));
    focusDocument();
    if (event.detail >= 3) return selectParagraph(next);
    dragging = true;
  });
  /** 세 번 누르면 그 문단(표 칸) 전체를 고른다. */
  function selectParagraph(at: Caret) {
    const here = track();
    act(() => {
      const { paragraph } = here(at);
      place({ paragraph, offset: 0 }, false);
      place({ paragraph, offset: charsOf(paragraph).length }, true);
    });
  }
  window.addEventListener('mousemove', (event) => {
    // 뗌(mouseup)을 놓치면(창 밖에서 뗌 · 창이 앞으로 오는 첫 클릭) 끌기가 남아 손만 움직여도 커서로 화면이 끌려간다 — 단추를 보고 끝낸다.
    if (dragging && !(event.buttons & 1)) dragging = false;
    if (!dragging) return;
    const next = pointCaret(event);
    const here = track();
    if (next) act(() => place(here(next), true));
    pull(event.clientX, event.clientY);
  });
  window.addEventListener('mouseup', () => (dragging = false));
  /** 고르며 끄는 손이 쪽 창의 위 · 아래 끝에 닿으면 그쪽으로 흘려 가며 이어 고른다(멀리 넘길수록 빠르게). */
  let pullTimer = 0;
  function pull(x: number, y: number) {
    window.clearInterval(pullTimer);
    const box = pagesRoot.getBoundingClientRect();
    const over = y < box.top + PULL_EDGE ? y - box.top - PULL_EDGE : y > box.bottom - PULL_EDGE ? y - box.bottom + PULL_EDGE : 0;
    if (over === 0 || box.height < PULL_EDGE * 4) return;
    pullTimer = window.setInterval(() => {
      if (!dragging) return window.clearInterval(pullTimer);
      pagesRoot.scrollTop += Math.max(-60, Math.min(60, over / 2));
      const inside = Math.max(box.top + 1, Math.min(box.bottom - 1, y));
      const next = caretUnder(document.elementFromPoint(x, inside), x, inside);
      if (next && !holding) place(next, true);
    }, 40);
  }

  /** 누른 자리의 그림(글 줄이 그림 아래쪽을 덮으니 대상이 아니라 자리로 찾는다). */
  function pictureAt(event: MouseEvent): HTMLImageElement | null {
    const all = pagesRoot.querySelectorAll<HTMLImageElement>('img.nk-image[data-image]');
    return (
      Array.from(all).find((picture) => {
        const box = picture.getBoundingClientRect();
        return event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
      }) ?? null
    );
  }
  function clearPicture() {
    pagesRoot.querySelectorAll('.nk-image-frame').forEach((frame) => frame.remove());
  }
  /** 그림 고르기: 테두리 + 오른쪽 아래 손잡이. 손잡이를 끌면 비율을 잠근 채 크기가 따라오고, 놓으면 그 배율로 다시 굽는다. */
  function selectPicture(picture: HTMLImageElement) {
    const frame = document.createElement('div');
    frame.className = 'nk-image-frame';
    const handle = document.createElement('div');
    handle.className = 'nk-image-handle';
    frame.append(handle);
    const fit = () => {
      frame.style.left = picture.style.left;
      frame.style.top = picture.style.top;
      frame.style.width = picture.style.width;
      frame.style.height = picture.style.height;
    };
    fit();
    picture.after(frame);
    handle.addEventListener('mousedown', (event) => {
      if (event.button !== 0 || !canEdit()) return;
      event.preventDefault();
      event.stopPropagation();
      const [startX, startY] = [event.clientX, event.clientY];
      const width = parseFloat(picture.style.width);
      const height = parseFloat(picture.style.height);
      const ratio = height / width;
      let next = width;
      const move = (moved: MouseEvent) => {
        // 가로 · 세로 중 더 많이 끈 쪽을 따른다 — 세로는 늘 비율대로.
        const dx = moved.clientX - startX;
        const dy = (moved.clientY - startY) / ratio;
        next = Math.max(8, width + (Math.abs(dx) >= Math.abs(dy) ? dx : dy));
        picture.style.width = `${next}px`;
        picture.style.height = `${next * ratio}px`;
        fit();
      };
      const up = () => {
        window.removeEventListener('mousemove', move);
        window.removeEventListener('mouseup', up);
        const scale = next / width;
        if (Math.abs(scale - 1) < 0.01) return;
        const id = picture.dataset.image!;
        void exclusive('그림 크기', () => editorResizeImage(id, scale));
      };
      window.addEventListener('mousemove', move);
      window.addEventListener('mouseup', up);
    });
  }
  window.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') clearPicture();
  });
  // 스크롤하면 기다리던 「커서 보이기」(다시 굽기가 끝나면 커서로 옮기기)를 버린다 — 사용자가 다른 곳을 보러 갔다.
  pagesRoot.addEventListener('wheel', () => (reveal = false), { passive: true });
  pagesRoot.addEventListener('dblclick', (event) => {
    // 낱말 고르기: 공백 사이.
    const at = pointCaret(event);
    if (!at) return;
    const chars = charsOf(at.paragraph);
    let a = at.offset;
    let b = at.offset;
    while (a > 0 && chars[a - 1] !== ' ') a -= 1;
    while (b < chars.length && chars[b] !== ' ') b += 1;
    const here = track();
    act(() => {
      place(here({ ...at, offset: a }), false);
      place(here({ ...at, offset: b }), true);
    });
  });

  input.addEventListener('keydown', (event) => {
    if (composing || event.isComposing || !caret) return;
    const meta = event.metaKey || event.ctrlKey;
    if (meta && ['b', 'i', 'u'].includes(event.key.toLowerCase())) {
      event.preventDefault();
      const format = ({ b: 'bold', i: 'italic', u: 'underline' } as const)[event.key.toLowerCase() as 'b' | 'i' | 'u'];
      void pageFormat(format);
      return;
    }
    // 복사 · 잘라내기: 숨은 입력칸에는 고른 글이 없어 WebKit 이 copy/cut 이벤트를 보내지 않는다 — 키를 직접 받는다.
    if (meta && ['c', 'x'].includes(event.key.toLowerCase()) && span()) {
      event.preventDefault();
      clip(event.key.toLowerCase() === 'x');
      return;
    }
    if (meta && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      void history(event.shiftKey ? 'redo' : 'undo');
      return;
    }
    // 윈도 관습의 다시 하기(메뉴 「다시 하기」도 이 키를 보낸다).
    if (meta && event.key.toLowerCase() === 'y' && !event.shiftKey) {
      event.preventDefault();
      void history('redo');
      return;
    }
    if (meta && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      selectAll();
      return;
    }
    // 강제 쪽나눔(워드 Ctrl+Enter · 맥 ⌘+Enter): 커서 자리에서 문단을 나누고 뒤 조각을 새 쪽으로.
    if (meta && event.key === 'Enter') {
      event.preventDefault();
      act(() => pageBreak());
      return;
    }
    const move = caretMove(event);
    if (move) {
      event.preventDefault();
      const { shiftKey } = event;
      act(() => key(move.name, shiftKey, move.unit));
      return;
    }
    if (meta) return;
    // Tab: 포커스를 옮기지 않고 탭 문자를 넣는다(통특기도 본문에 0x09 를 그대로 둔다).
    if (event.key === 'Tab' && !event.altKey) {
      event.preventDefault();
      if (isCell(caret.paragraph)) {
        const shift = event.shiftKey;
        act(() => nextCell(shift ? -1 : 1));
        return;
      }
      // ⇧Tab = 들여쓰기 취소(워드 · 한글과 같게). 전엔 탭 문자를 넣어 글이 도리어 오른쪽으로 밀렸다.
      if (event.shiftKey) {
        q<HTMLButtonElement>('[data-action="outdent"]').click();
        return;
      }
      act(() => insertText('\t'));
      return;
    }
    if (event.key === 'Enter' || event.key === 'Escape') {
      event.preventDefault();
      const { key: name } = event;
      act(() => key(name, false));
    }
  });
  // 한글 조합: 조합 중인 글은 커서 자리에 덧그리고, 조합이 끝나면 넣는다. 입력 칸은 늘 넣은 뒤 비운다
  // (WebKit 은 마지막 input 이 compositionend 앞에 올 때가 있다 — 어느 쪽이 먼저 와도 한 번만 넣는다).
  input.addEventListener('compositionstart', () => (composing = true));
  input.addEventListener('compositionend', () => {
    composing = false;
    const text = input.value;
    input.value = '';
    act(() => insertReviewed(text));
    paint();
  });
  input.addEventListener('input', () => {
    if (composing) return paint();
    const text = input.value;
    input.value = '';
    if (text) act(() => insertReviewed(text));
  });
  const selectedText = () => {
    const selection = span();
    return selection ? pieces(selection).map(([id, a, b]) => charsOf(id).slice(a, b).join('')).join('\n') : null;
  };
  function clip(cut: boolean) {
    const whole = span();
    if (!whole) return;
    const text = selectedText() ?? '';
    const spans = pieces(whole);
    let written: Promise<unknown>;
    if (typeof ClipboardItem === 'undefined' || spans.some(([id]) => isCell(id))) {
      written = navigator.clipboard.writeText(text);
    } else {
      // 서식째(text/html): 워드 · 서안 붙여넣기가 굵게 · 첨자를 잇는다. 사용자 동작 안에서 쓰도록 HTML 은 약속으로 넘긴다.
      const html = commit()
        .then(() => editorFormattedHtml(spans))
        .then((value) => new Blob([value], { type: 'text/html' }));
      written = navigator.clipboard
        .write([new ClipboardItem({ 'text/plain': new Blob([text], { type: 'text/plain' }), 'text/html': html })])
        .catch(() => navigator.clipboard.writeText(text));
    }
    const unwritten = (after: string) => warn(`클립보드에 쓰지 못했습니다 — ${after}`);
    if (!cut || !canEdit()) return void written.catch(() => unwritten('다시 복사하세요.'));
    // 잘라내기는 클립보드에 쓴 것을 확인한 뒤에 지운다(먼저 지우면 고른 문단이 사라져 HTML 도 읽지 못한다) · 그동안 친 키는 모아 둔다.
    holding += 1;
    const late = new Promise((_, reject) => window.setTimeout(() => reject(new Error('clipboard_timeout')), CLIPBOARD_WAIT));
    void Promise.race([written, late])
      .then(
        () => () => {
          if (pieces(whole).map(([id, a, b]) => charsOf(id).slice(a, b).join('')).join('\n') !== text) return unwritten('그사이 글이 바뀌어 지우지 않았습니다.');
          [anchor, caret] = [whole.from, whole.to];
          deleteSelection();
        },
        () => () => unwritten('글을 지우지 않았습니다. 다시 잘라내세요.'),
      )
      .then((finish) => {
        holding -= 1;
        finish();
        flush();
      });
  }

  function selectAll() {
    const list = view?.paragraphs ?? [];
    if (list.length === 0) return;
    const last = list[list.length - 1].id;
    act(() => {
      place({ paragraph: list[0].id, offset: 0 }, false);
      place({ paragraph: last, offset: charsOf(last).length }, true);
    });
  }

  const compare = (a: Caret, b: Caret) => order(a.paragraph) - order(b.paragraph) || a.offset - b.offset;
  /** 우클릭 메뉴(macOS 메뉴). 고른 곳 밖을 누르면 커서를 그리로 옮긴다(편집기들처럼) · 안이면 고른 것을 둔다. */
  pagesRoot.addEventListener('contextmenu', (event) => {
    event.preventDefault();
    if (!view) return;
    const at = pointCaret(event);
    const selection = span();
    const inside =
      at &&
      selection &&
      compare(at, selection.from) >= 0 &&
      compare(at, selection.to) <= 0;
    const here = track();
    if (at && !inside) act(() => place(here(at), false));
    focusDocument();
    const cell = (event.target as HTMLElement).closest<HTMLElement>('[data-cell]')?.dataset.cell ?? null;
    void contextMenu(cell, pictureAt(event)).catch((error) => fail('메뉴', error));
  });
  /** 【도면】 절의 마지막 문단(그 뒤에 새 【도 N】) — 【도면】이 없으면 null. */
  function drawingsEnd(): string | null {
    const list = view?.paragraphs ?? [];
    const start = list.findIndex((paragraph) => paragraph.text.trim() === '【도면】');
    if (start < 0) return null;
    let end = start;
    for (let i = start + 1; i < list.length; i += 1) {
      const text = list[i].text.trim();
      if (/^【[^】]*】$/.test(text) && !/^【도 [A-Za-z0-9]+】$/.test(text)) break;
      end = i;
    }
    return list[end].id;
  }

  /** 식별항목 넣기(통특기 매뉴얼 4.5.3): 번호를 묻고(같은 종류 가장 큰 번호 + 1 을 채워 둔다) 커서 문단 아래(문단 맨 앞이면 위)에
   *  표제 + 빈 문단. 「도」는 커서 앞 · 뒤 【도 #】 사이에 빈 번호가 있으면 그 번호로 커서 자리에, 없으면 다음 번호로 【도면】 맨 끝에. */
  async function insertItem(kind: string) {
    if (!caret || !canEdit() || inCell(caret.paragraph)) return;
    const list = view?.paragraphs ?? [];
    const found = list
      .map((paragraph, index) => ({ index, match: paragraph.text.match(/^【(.+) ([A-Za-z0-9]+)】$/) }))
      .filter(({ match }) => match?.[1] === kind)
      .map(({ index, match }) => ({ index, number: match![2] }));
    const numbers = found.map(({ number }) => number);
    let at = caret.paragraph;
    let before = caret.offset === 0 && charsOf(caret.paragraph).length > 0;
    let suggested = String(Math.max(0, ...numbers.map((number) => parseInt(number, 10) || 0)) + 1);
    if (kind === '도') {
      const here = order(caret.paragraph);
      const value = (number: string) => parseInt(number, 10);
      const previous = found.filter(({ index }) => index <= here).at(-1);
      const next = found.find(({ index }) => index > here);
      const gap = previous && next && value(next.number) - value(previous.number) > 1;
      if (gap) suggested = String(value(previous.number) + 1);
      else {
        const end = drawingsEnd();
        if (end) [at, before] = [end, false];
      }
    }
    const number = await askNumber(root, kind, suggested);
    focusDocument();
    if (!number) return;
    await insertItems(at, before, kind, [number], numbers);
  }

  async function insertItems(at: string, before: boolean, kind: string, wanted: string[], existing: string[]) {
    await structural('식별항목 넣기', async () => {
      const result = await editorInsertItem(at, before, kind, wanted);
      return { next: result.view, caret: { paragraph: result.body, offset: 0 } };
    });
    const twice = wanted.filter((number) => existing.includes(number));
    if (twice.length) {
      warn(`【${kind} ${twice.join('】 · 【' + kind + ' ')}】이 이미 있습니다 — 같은 번호는 보정서 만들 때 통특기가 거절합니다(E-243)`);
    }
  }

  /** 도(범위지정): 「2-4」 · 「5, 7」 → 【도 2】 · 【도 3】 · 【도 4】를 【도면】 맨 끝(없으면 커서 아래)에 한 번에. */
  async function insertFigureRange() {
    if (!caret || !canEdit() || inCell(caret.paragraph)) return;
    const existing = (view?.paragraphs ?? [])
      .map((paragraph) => paragraph.text.match(/^【도 ([A-Za-z0-9]+)】$/)?.[1])
      .filter((number): number is string => Boolean(number));
    const next = Math.max(0, ...existing.map((number) => parseInt(number, 10) || 0)) + 1;
    const numbers = await askFigureRange(root, `${next}-${next + 1}`);
    focusDocument();
    if (!numbers) return;
    const end = drawingsEnd();
    await insertItems(end ?? caret.paragraph, false, '도', numbers, existing);
  }

  /** 표준식별항목: 문서에 아직 없는 번호 없는 표제를 골라 작성지침 차례 자리에 넣는다(커서와 무관 · 커서는 빈 본문으로). */
  async function insertStandardHeading() {
    if (!canEdit() || !view) return;
    const present = new Set(view.paragraphs.map((paragraph) => standardName(paragraph.text.trim().replace(/^【|】$/g, ''))));
    const missing = STANDARD_HEADINGS.filter((name) => !present.has(name));
    if (missing.length === 0) {
      warn('표준식별항목이 모두 있습니다');
      return;
    }
    const name = await askStandardHeading(root, missing);
    focusDocument();
    if (!name) return;
    await structural('표준식별항목 넣기', async () => {
      const result = await editorInsertStandardHeading(name);
      return { next: result.view, caret: { paragraph: result.body, offset: 0 } };
    });
  }

  /** 서열목록 넣기: ST.26 파일을 고르면 【서열목록】 · 첨부 줄을 넣고 커서를 첨부 줄로(취소면 그대로). */
  async function insertSequenceListing() {
    if (!canEdit() || !view) return;
    const current = view;
    let picked = false;
    await structural('서열목록 넣기', async () => {
      const result = await editorInsertSequenceListing();
      if (!result) return { next: current, caret: null };
      picked = true;
      return { next: result.view, caret: { paragraph: result.body, offset: 0 } };
    });
    if (picked) say('서열목록을 넣었습니다 — 파일은 HLT 에 들어가지 않고, 제출파일을 만들 때 그 경로에서 읽어 함께 싣습니다');
  }

  /** 그림 파일(JPG · TIFF)을 골라 커서 문단 뒤에 그림 문단으로 넣는다 · 커서는 그대로. */
  /** 표 칸이면 칸 글의 커서 자리에, 아니면 커서 문단 뒤에 그림 문단으로. */
  async function insertPicture() {
    if (!caret || !canEdit()) return;
    const { paragraph: at, offset } = caret;
    await structural('이미지 넣기', async () => ({
      next: await editorInsertPicture(at, isCell(at) ? offset : undefined),
      caret: null,
    }));
  }

  /** 표준서식으로 고침(통특기 매뉴얼 4.3.3): 본문 줄 간격 280% · 글자 12pt(되돌리기 한 번). 고친 문단 수(못 하면 null). */
  async function standardizeFormat(): Promise<number | null> {
    if (!canEdit()) return null;
    let changed = 0;
    await structural('표준서식으로 고침', async () => {
      const result = await editorStandardizeFormat();
      changed = result.changed;
      return { next: result.view, caret };
    });
    say(changed ? `${changed}문단을 표준서식으로 고쳤습니다.` : '이미 표준서식입니다(줄 간격 280% · 12pt).');
    return changed;
  }

  /** 그림 붙이기(통특기 매뉴얼 4.7.2): ⌘V 의 그림은 흑백 2색(「붙이기」) · 「색 그대로」는 원본 색(「이미지 붙이기 › Color」).
   *  커서 문단 아래(표 칸이면 칸 안 그 자리). */
  async function pastePicture(blob: Blob, monochrome: boolean) {
    if (!caret || !canEdit()) return;
    const { paragraph: at, offset } = caret;
    const base64 = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '');
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(blob);
    });
    await structural(monochrome ? '그림 붙이기(흑백)' : '그림 붙이기(색 그대로)', async () => ({
      next: await editorPastePicture(at, isCell(at) ? offset : undefined, base64, monochrome),
      caret: null,
    }));
  }

  /** 클립보드에서 그림 하나(없으면 null) — 「그림 붙이기(색 그대로)」 메뉴. */
  async function clipboardPicture(): Promise<Blob | null> {
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find((value) => value.startsWith('image/'));
        if (type) return await item.getType(type);
      }
    } catch {
      /* 권한 · 빈 클립보드 */
    }
    return null;
  }

  /** 식별항목 삭제(통특기 「단락삭제」 창): 종류 + 번호(쉼표 · 범위)를 묻고 지운다. 커서가 표제 위면 그 종류 · 번호를 채워 둔다.
   *  【청구항 N】은 내용 문단까지 지운다(통특기와 같다) · 뒤 번호는 그대로. 커서는 지운 첫 표제의 앞 문단 끝으로. */
  async function removeItem() {
    if (!canEdit()) return;
    const here = caret ? charsOf(caret.paragraph).join('').match(/^【(.+) ([A-Za-z0-9]+)】$/) : null;
    const asked = await askRemoval(root, here?.[1] ?? '청구항', here?.[2] ?? '');
    focusDocument();
    if (!asked) return;
    const first = (view?.paragraphs ?? []).findIndex((paragraph) => paragraph.text === `【${asked.kind} ${asked.numbers[0]}】`);
    const previous = first > 0 ? view!.paragraphs[first - 1].id : null;
    const offset = previous ? charsOf(previous).length : 0;
    await structural('식별항목 삭제', async () => ({
      next: await editorRemoveItems(asked.kind, asked.numbers),
      caret: previous ? { paragraph: previous, offset } : null,
    }));
  }

  /** ⌘G 가기: 식별번호 · 청구항 · 도 · 표제 → 그 문단 첫머리로. */
  async function go() {
    const found = await askGo(
      root,
      // 식별번호 없는 문서는 매겨질 번호로도 간다.
      (text) => goTarget(text, (view?.paragraphs ?? []).map((p) => (p.number || !planned.has(p.id) ? p : { ...p, number: planned.get(p.id) }))),
      focusDocument,
    );
    if (!found) return;
    jumpTo(found.id);
    say(`가기: ${found.text}`);
  }

  /** 보정서 앞 청구항 인용 점검(「그래도 만들기」면 참). */
  const reviewCitations = (issues: CitationIssueDto[]) =>
    askCitations(root, issues, {
      go: (claim) => {
        const target = view?.paragraphs.find((paragraph) => paragraph.text.trim() === `【청구항 ${claim}】`);
        if (target) place({ paragraph: target.id, offset: 0 }, false);
      },
      closed: focusDocument,
    });

  /** 제출 전 점검 창(「그래도 만들기」면 참) — `options.viewOnly` 는 보기만. */
  const submitReview = (issues: SubmitIssueDto[], options?: { viewOnly?: boolean; focusId?: string | null }) =>
    askSubmit(
      root,
      issues,
      {
        go: jumpTo,
        fixFormat: standardizeFormat,
        fixSpaces: async () => {
          if (!canEdit()) return null;
          await exclusive('공백 두 칸 고치기', editorFixDoubleSpaces);
          return editorSubmissionChecks().catch(() => issues);
        },
        closed: focusDocument,
      },
      options,
    );

  /** 그림 크기를 mm 로 넣기(비율 고정) → 그 배율로 다시 굽는다. */
  async function pictureSize(picture: HTMLImageElement) {
    // 인쇄는 그림을 표시 크기보다 0.76pt 작게 그린다(print.rs DRAW_INSET_WIDTH/HEIGHT) — 되돌려 표시 크기로 보인다.
    const mm = (pt: number) => ((pt + 0.76) * 25.4) / 72;
    const width = mm(parseFloat(picture.dataset.width ?? '0'));
    const height = mm(parseFloat(picture.dataset.height ?? '0'));
    if (!(width > 0 && height > 0)) return;
    const scale = await askPictureScale(root, width, height, focusDocument);
    if (scale !== null && Math.abs(scale - 1) >= 0.001) void exclusive('그림 크기', () => editorResizeImage(picture.dataset.image!, scale));
  }

  /** 우클릭한 표 칸 기준의 표 메뉴(줄 · 칸 번호는 0 부터 · 넣기 번호 = 새 줄/칸이 설 자리). */
  function tableItems(at: CellPositionDto) {
    const table_id = at.table_id;
    const item = (text: string, operation: TableOperationDto, enabled = true) => ({
      text,
      enabled,
      action: () => void structural(text, async () => ({ next: await editorTableEdit(operation), caret: null })),
    });
    const lastRow = at.row + at.rowspan - 1;
    const lastColumn = at.column + at.colspan - 1;
    return [
      item('위에 줄 넣기', { kind: 'insert_row', table_id, index: at.row }),
      item('아래에 줄 넣기', { kind: 'insert_row', table_id, index: lastRow + 1 }),
      item('줄 지우기', { kind: 'delete_row', table_id, index: at.row }, at.rows > 1),
      { item: 'Separator' as const },
      item('왼쪽에 칸 넣기', { kind: 'insert_column', table_id, index: at.column }),
      item('오른쪽에 칸 넣기', { kind: 'insert_column', table_id, index: lastColumn + 1 }),
      item('칸 지우기', { kind: 'delete_column', table_id, index: at.column }, at.columns > 1),
      { item: 'Separator' as const },
      item(
        '오른쪽 칸과 합치기',
        { kind: 'merge', table_id, row: at.row, column: at.column, row_end: lastRow, column_end: lastColumn + 1 },
        lastColumn + 1 < at.columns,
      ),
      item(
        '아래 칸과 합치기',
        { kind: 'merge', table_id, row: at.row, column: at.column, row_end: lastRow + 1, column_end: lastColumn },
        lastRow + 1 < at.rows,
      ),
      item('합친 칸 나누기', { kind: 'split', table_id, row: at.row, column: at.column }, at.rowspan > 1 || at.colspan > 1),
      { item: 'Separator' as const },
      {
        text: '표 지우기',
        action: () => void structural('표 지우기', async () => ({ next: await editorDeleteTable(table_id), caret: null })),
      },
    ];
  }

  /** 표 그리기: 줄 · 칸 수를 묻고 커서 문단 아래에 새 표 → 첫 칸을 칸 창으로 연다. */
  async function insertTable() {
    const after = caret?.paragraph;
    if (inCell(after)) return;
    if (!after || !canEdit()) {
      say('표: 넣을 자리(문단)를 먼저 누르세요.');
      return;
    }
    const size = await askTableSize(root);
    focusDocument();
    if (!size) return;
    await structural('표 넣기', async () => ({
      next: (await editorInsertTable(after, size.rows, size.columns)).view,
      caret: null,
    }));
  }

  async function contextMenu(cell: string | null, picture: HTMLImageElement | null = null) {
    const has = span() !== null;
    const editable = Boolean(view?.editable);
    const at = cell && editable ? await editorCellPosition(cell).catch(() => null) : null;
    const format = (text: string, accelerator: string | undefined, value: CharacterFormatDto) => ({
      text,
      accelerator,
      enabled: has && editable,
      action: () => void pageFormat(value),
    });
    const button = (action: string) => () => q<HTMLButtonElement>(`[data-action="${action}"]`).click();
    const menu = await Menu.new({
      items: [
        { text: '잘라내기', accelerator: 'CmdOrCtrl+X', enabled: has && editable, action: () => clip(true) },
        { text: '복사', accelerator: 'CmdOrCtrl+C', enabled: has, action: () => clip(false) },
        // 붙여넣기는 macOS 기본 항목 — 웹뷰에 paste 를 보내 숨은 입력 칸의 paste 처리로 들어온다(클립보드 읽기 권한이 필요 없다).
        { item: 'Paste', text: '붙여넣기' },
        { text: '모두 선택', accelerator: 'CmdOrCtrl+A', action: selectAll },
        { item: 'Separator' },
        format('굵게', 'CmdOrCtrl+B', 'bold'),
        format('기울임', 'CmdOrCtrl+I', 'italic'),
        format('밑줄', 'CmdOrCtrl+U', 'underline'),
        format('위첨자', undefined, 'superscript'),
        format('아래첨자', undefined, 'subscript'),
        { item: 'Separator' },
        { text: '들여쓰기', enabled: caret !== null && editable, action: button('indent') },
        { text: '들여쓰기 취소', enabled: caret !== null && editable, action: button('outdent') },
        { item: 'Separator' },
        { text: '되돌리기', accelerator: 'CmdOrCtrl+Z', action: () => void history('undo') },
        { text: '다시 하기', accelerator: 'Shift+CmdOrCtrl+Z', action: () => void history('redo') },
        { item: 'Separator' },
        {
          text: '식별항목',
          enabled: caret !== null && editable,
          items: [
            ...ITEM_KINDS.map((kind) => ({ text: kind, action: () => void insertItem(kind) })),
            { item: 'Separator' },
            { text: '도(범위지정)…', action: () => void insertFigureRange() },
            { text: '표준식별항목…', action: () => void insertStandardHeading() },
          ],
        },
        { text: '식별항목 삭제', enabled: editable, action: () => void removeItem() },
        {
          text: '이미지 파일 선택하기',
          enabled: caret !== null && editable,
          action: () => void insertPicture(),
        },
        {
          text: '그림 붙이기(색 그대로)',
          enabled: caret !== null && editable,
          action: async () => {
            const blob = await clipboardPicture();
            if (blob) await pastePicture(blob, false).catch((error) => fail('그림 붙이기', error));
            else say('클립보드에 그림이 없습니다.');
          },
        },
        { text: '그림 크기…', enabled: picture !== null && editable, action: () => picture && void pictureSize(picture) },
        {
          text: '그림 바꾸기…',
          enabled: picture !== null && editable,
          action: () => picture && void exclusive('그림 바꾸기', () => editorReplacePicture(picture.dataset.image!)),
        },
        { text: '표', enabled: at !== null, items: at ? tableItems(at) : [] },
        { item: 'Separator' },
        { text: '찾기·바꾸기', accelerator: 'CmdOrCtrl+F', action: button('find') },
      ],
    });
    await menu.popup();
  }

  input.addEventListener('paste', (event) => {
    event.preventDefault();
    const text = event.clipboardData?.getData('text/plain').replace(/\r\n?/g, '\n') ?? '';
    // 글 없이 그림만 든 클립보드(캡처 · 그림 복사) → 흑백 그림으로(통특기 「붙이기」와 같다).
    const picture = [...(event.clipboardData?.files ?? [])].find((file) => file.type.startsWith('image/'));
    if (!text && picture) {
      void pastePicture(picture, true).catch((error) => fail('그림 붙이기', error));
      return;
    }
    // 서식이 있는 HTML(워드 · 서안 복사)이면 서식째 · 아니면(표 칸 포함) 글만.
    const runs = caret && !isCell(caret.paragraph) ? htmlRuns(event.clipboardData?.getData('text/html') ?? '') : null;
    if (runs) {
      const plain = runs.map(([value]) => value).join('');
      return act(() => insertReviewed(plain, (fix) => pasteFormatted(runs.map(([value, formats]) => [fix(value), formats]))));
    }
    act(() => insertReviewed(text));
  });

  /** 쪽에서 고른 글자에 서식을 건다(고른 것은 그대로 남는다). */
  async function pageFormat(format: CharacterFormatDto) {
    if (caret && isCell(caret.paragraph)) return say('표 칸 글자모양은 아직 바꿀 수 없습니다.');
    const whole = span();
    if (whole && !range()) {
      if (!canEdit()) return;
      const keep = { caret, anchor };
      await structural('글자모양', async () => ({ next: await editorToggleFormatSpans(pieces(whole), format), caret: null }));
      caret = keep.caret;
      anchor = keep.anchor;
      return paint();
    }
    const selection = range();
    if (!caret || !selection) {
      say('서식: 쪽에서 글자를 끌어 고른 뒤 누르세요.');
      return;
    }
    if (!canEdit()) return;
    const id = caret.paragraph;
    const keep = { caret, anchor };
    await structural('글자모양', async () => ({
      next: await editorToggleFormat(id, selection[0], selection[1], format),
      caret: null,
    }));
    caret = keep.caret;
    anchor = keep.anchor;
    paint();
  }

  /** 되돌리기 · 다시 하기: 친 글을 먼저 보낸다. 커서는 바뀐 글 끝으로(글이 안 바뀌었으면 있던 자리). */
  async function history(which: 'undo' | 'redo') {
    await structural(which === 'undo' ? '되돌리기' : '다시 하기', async () => {
      const before = view?.paragraphs ?? [];
      const next = await (which === 'undo' ? editorUndo() : editorRedo());
      return { next, caret: caret && changeEnd(before, next.paragraphs) };
    });
  }

  const countLabel = q<HTMLSpanElement>('.find-count');
  const findArgs = (): [string, FindFormatDto | null, FindOptionsDto] => [
    q<HTMLInputElement>('.find-text').value,
    (q<HTMLSelectElement>('.find-format').value || null) as FindFormatDto | null,
    Object.fromEntries(
      [...root.querySelectorAll<HTMLButtonElement>('.find-option')].map((button) => [
        button.dataset.option!,
        button.getAttribute('aria-pressed') === 'true',
      ]),
    ) as FindOptionsDto,
  ];
  for (const button of root.querySelectorAll<HTMLButtonElement>('.find-option')) {
    button.addEventListener('click', () =>
      button.setAttribute('aria-pressed', String(button.getAttribute('aria-pressed') !== 'true')),
    );
  }
  /** 정규식으로 찾는 중이면 그 조건(바꾸기에 넘겨 `$1` 을 채운다). */
  const regexPattern = () => {
    const [text, format, options] = findArgs();
    return options.regex ? { text, format, ...options } : null;
  };
  /** 찾기 범위(식별번호 · 보정안 오기 정정에서) — 없으면 문서 전체. */
  let findScope: string[] | null = null;
  /** 사용자가 고른 범위(절 · 고른 곳) — 보정안 번호 범위와 따로 · 새로 쳐도 남는다. 고른 곳은 고를 때 얼려 둔다. */
  let findRange: { kind: 'description' | 'claims' | 'span'; from?: Caret; to?: Caret; here?: (at: Caret) => Caret } | null = null;
  const RANGE_LABEL = { description: '상세설명', claims: '청구항', span: '고른 곳' } as const;
  const rangeSelect = q<HTMLSelectElement>('.find-range');
  rangeSelect.addEventListener('change', () => {
    const kind = rangeSelect.value as '' | 'description' | 'claims' | 'span';
    if (kind === 'span') {
      const picked = span();
      if (!picked) {
        countLabel.textContent = '고른 곳만: 쪽에서 범위를 먼저 고르세요';
        rangeSelect.value = '';
        findRange = null;
        return;
      }
      findRange = { kind, ...picked, here: track() };
    } else findRange = kind ? { kind } : null;
    countLabel.textContent = '';
  });
  const findKey = () => JSON.stringify([...findArgs(), findScope, findRange]);
  const setScope = (numbers: string[] | null) => {
    findScope = numbers;
    const label = q<HTMLElement>('.find-scope');
    label.hidden = !numbers;
    label.querySelector('span')!.textContent = numbers ? `범위 【${numbers.join('】, 【')}】` : '';
  };
  /** 보정안 번호 범위 안 결과만(번호 문단). */
  const byNumbers = (matches: FindMatchDto[]) => {
    if (!findScope) return matches;
    const inside = new Set(view?.paragraphs.filter((p) => p.number && findScope!.includes(p.number)).map((p) => p.id));
    return matches.filter((match) => inside.has(match.paragraph_id));
  };
  /** 고른 범위 안 결과만(절 · 고른 곳 [from, to) 안에 통째로). */
  const byRange = (matches: FindMatchDto[]) => {
    const range = findRange;
    if (!range) return matches;
    if (range.kind === 'span') {
      const [from, to] = [range.here!(range.from!), range.here!(range.to!)];
      return matches.filter(
        (m) => compare(from, { paragraph: m.paragraph_id, offset: m.start }) <= 0 && compare({ paragraph: m.paragraph_id, offset: m.end }, to) <= 0,
      );
    }
    const sections = sectionOf(view?.paragraphs ?? []);
    return matches.filter((match) => sections.get(match.paragraph_id) === range.kind);
  };
  /** 찾기 · 모두 바꾸기가 함께 쓰는 거르기. */
  const scoped = (matches: FindMatchDto[]) => byRange(byNumbers(matches));
  /** 그 번호 문단 안에서 그 말을 찾기 막대로(「다음 찾기」로 차례로). */
  async function findIn(text: string, numbers: string[]) {
    q<HTMLInputElement>('.find-text').value = text;
    q<HTMLSelectElement>('.find-format').value = '';
    rangeSelect.value = '';
    findRange = null;
    setScope(numbers);
    q<HTMLElement>('.find-bar').hidden = false;
    await findNext();
  }
  q<HTMLInputElement>('.find-text').addEventListener('input', () => setScope(null));
  /** 걸기 뒤 남은 오기 정정(누를 때마다 다음 것). */
  let leftNotes: DescriptionNoteDto[] = [];
  let leftAt = 0;
  const leftButton = q<HTMLButtonElement>('.review-left');
  leftButton.addEventListener('click', () => {
    const note = leftNotes[leftAt % leftNotes.length];
    leftAt += 1;
    if (note) void findIn(note.wrong, note.paragraphs);
  });
  const replaceText = () => q<HTMLInputElement>('.replace-text').value;
  const replaceFormat = () => q<HTMLSelectElement>('.replace-format').value as ReplaceFormatDto;

  const FORMAT_LABEL: Record<string, string> = {
    superscript: '위첨자', subscript: '아래첨자', bold: '굵게', italic: '기울임', underline: '밑줄', plain: '서식 없는',
  };

  const findFailed = (error: unknown) => {
    countLabel.textContent = `찾을 글 오류: ${(error as { details?: { message?: string } })?.details?.message ?? describe(error)}`;
  };
  /** 지금 조건으로 다시 찾는다(판이 바뀌었거나 조건이 바뀌었을 때). `false` = 찾을 글이 잘못되었다(까닭은 보였다). */
  async function research(): Promise<boolean> {
    const [text, format, options] = findArgs();
    try {
      found = scoped(await editorFind(text, format, options));
    } catch (error) {
      found = [];
      foundKey = '';
      findFailed(error);
      return false;
    }
    foundKey = findKey();
    foundView = view;
    foundAt = -1;
    return true;
  }

  /** 커서 뒤 첫 결과(없으면 처음으로 돌아간다). */
  function nextFrom(at: Caret | null): number {
    if (!at) return 0;
    const here = order(at.paragraph);
    const index = found.findIndex((match) => {
      const there = order(match.paragraph_id);
      return there > here || (there === here && match.start >= at.offset);
    });
    return index < 0 ? 0 : index;
  }

  /** 커서(고른 곳 처음) 앞 마지막 결과(없으면 끝으로 돌아간다). */
  function previousFrom(at: Caret | null): number {
    const index = at ? found.map((match) => compare({ paragraph: match.paragraph_id, offset: match.end }, at) <= 0).lastIndexOf(true) : -1;
    return index < 0 ? found.length - 1 : index;
  }

  /** 다음(앞) 결과로: 조건이나 판이 바뀌었으면 다시 찾는다. 커서 뒤(앞) 첫 결과를 쪽 위에서 고른다. */
  async function findNext(back = false) {
    if (!view) return;
    await commit();
    const [text, format] = findArgs();
    if (!text && !format) {
      countLabel.textContent = '찾을 글이나 서식을 정하세요';
      return;
    }
    if ((foundKey !== findKey() || foundView !== view) && !(await research())) return;
    if (found.length === 0) {
      const what = [text && `「${text}」`, format && `${FORMAT_LABEL[format]} 글자`].filter(Boolean).join(' · ');
      const kind = findRange?.kind;
      const missing =
        (kind === 'description' || kind === 'claims') && ![...sectionOf(view.paragraphs).values()].includes(kind);
      countLabel.textContent = missing ? `이 문서에는 ${RANGE_LABEL[kind]} 절이 없습니다` : `${rangeName()}${what}: 찾는 것이 없습니다`;
      return;
    }
    foundAt = back ? previousFrom(span()?.from ?? caret) : nextFrom(caret);
    show(found[foundAt]);
  }

  const rangeName = () => (findRange ? `${RANGE_LABEL[findRange.kind]} · ` : '');

  /** 결과를 쪽 위에서 고른다 — 찾기 칸에 포커스를 둔 채(문단 창을 열면 다음 Enter 가 그 창에 줄바꿈으로 들어갔다). */
  function show(match: FindMatchDto) {
    countLabel.textContent = `${rangeName()}${foundAt + 1} / ${found.length} · …${match.context}…`;
    const page = view?.paragraph_pages[match.paragraph_id];
    if (page !== undefined) pageHost(page)?.scrollIntoView({ block: 'center' });
    anchor = { paragraph: match.paragraph_id, offset: match.start };
    caret = { paragraph: match.paragraph_id, offset: match.end };
    goalX = null;
    reveal = true;
    paint();
  }

  /** 지금 쪽 위에서 고른 것이 그 결과인가(보여 준 것만 바꾼다). */
  const showing = (match: FindMatchDto | undefined) =>
    !!match &&
    foundKey === findKey() &&
    foundView === view &&
    anchor?.paragraph === match.paragraph_id &&
    anchor.offset === match.start &&
    caret?.paragraph === match.paragraph_id &&
    caret.offset === match.end;

  q<HTMLInputElement>('.find-text').addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      void findNext(event.shiftKey);
    }
  });
  q<HTMLInputElement>('.replace-text').addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      q<HTMLButtonElement>('[data-action="replace-one"]').click();
    }
  });
  q<HTMLElement>('.find-bar').addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      q<HTMLElement>('.find-bar').hidden = true;
      focusDocument();
    }
  });
  document.addEventListener('keydown', (event) => {
    if ((event.metaKey || event.ctrlKey) && ['t', 'n'].includes(event.key.toLowerCase()) && !event.shiftKey) {
      event.preventDefault();
      void editorNewTab().catch((error) => fail(NEW_TAB, error));
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's' && view) {
      event.preventDefault();
      q<HTMLButtonElement>(`[data-action="${event.shiftKey ? 'save-as' : 'save'}"]`).click();
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'g' && view && !root.querySelector('.go-ask')) {
      event.preventDefault();
      void go();
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f' && !event.shiftKey && view) {
      event.preventDefault();
      q<HTMLElement>('.find-bar').hidden = false;
      q<HTMLInputElement>('.find-text').focus();
      q<HTMLInputElement>('.find-text').select();
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' && !root.querySelector('.palette-shade')) {
      event.preventDefault();
      openPalette();
      return;
    }
    if ((event.metaKey || event.ctrlKey) && (event.key === ']' || event.key === '[') && view) {
      event.preventDefault();
      void jumpEdit(event.key === ']');
    }
    // 문서 배율: ⌘+(⌘=) · ⌘− · ⌘0.
    if ((event.metaKey || event.ctrlKey) && ['=', '+', '-', '0'].includes(event.key)) {
      event.preventDefault();
      void zoomBy(event.key === '0' ? 0 : event.key === '-' ? -1 : 1);
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key === ',' && !root.querySelector('.settings-shade')) {
      event.preventDefault();
      openSettings();
    }
  });

  /** 설정: 시작할 때 읽고 · 어느 탭에서든 바꾸면(`settings-changed`) 모든 탭이 같은 값을 쓴다. */
  function applySettings(next: SettingsDto | null | undefined) {
    if (!next) return;
    const marksChanged = settings !== null && settings.marks_default !== next.marks_default;
    const first = settings === null;
    settings = next;
    autosaveMs = Math.max(1, next.autosave_minutes) * 60_000;
    setPageZoom(next.zoom);
    pinnedHost.style.height = `${next.pinned_height}px`;
    if (liveWanted !== next.live_checks && typeof next.live_checks === 'boolean') {
      liveWanted = next.live_checks;
      if (view) syncLive(true);
    }
    if (first) {
      pinnedWanted = next.pinned_on;
      if (pinnedWanted && view && !pinned.shown) showPinned();
    }
    if (first || marksChanged) {
      showMarks = next.marks_default;
      q<HTMLButtonElement>('[data-action="marks"]').setAttribute('aria-pressed', String(showMarks));
      for (const index of pages.keys()) redraw(index);
    }
  }
  void settingsGet()
    .then(applySettings)
    .catch(() => {});
  void listen<SettingsDto>('settings-changed', (event) => applySettings(event.payload)).catch(() => {});
  // 바탕이 알리는 한 줄(이미 연 파일이라 이 탭으로 옮겼다 등).
  void listen<string>('notice', (event) => say(event.payload)).catch(() => {});

  async function saveSettings(change: Partial<SettingsDto>) {
    if (!settings) settings = await settingsGet().catch(() => null);
    if (!settings) return say('설정을 읽지 못했습니다.');
    // 바로 걸고 나서 저장한다 — 저장이 끝나기 전에 또 누른 키(⌘− 연타)가 옛 값에서 세지 않게.
    const next = { ...settings, ...change };
    applySettings(next);
    try {
      applySettings(await settingsSet(next));
    } catch (error) {
      fail('설정 저장', error);
    }
  }

  /** 문서 배율: 쪽만 다시 그린다(같은 자리를 보도록 스크롤도 같은 비율로). */
  function setPageZoom(zoom: number) {
    q<HTMLButtonElement>('.zoom-level').textContent = `${Math.round(zoom * 100)}%`;
    const next = SCALE * zoom;
    if (next === scale) return;
    const ratio = next / scale;
    scale = next;
    if (!view) return;
    const top = pagesRoot.scrollTop;
    layout(view, false);
    pagesRoot.scrollTop = top * ratio;
    paint();
  }

  async function zoomBy(step: -1 | 0 | 1) {
    const zoom = nextZoom(settings?.zoom ?? 1, step);
    await saveSettings({ zoom });
    say(`문서 배율 ${Math.round(zoom * 100)}%`);
  }

  /** 설정 창: 숫자 칸 · 켬/끔 → 저장(모든 탭에 바로). */
  function openSettings() {
    const current = settings;
    if (!current) return say('설정을 읽는 중입니다 — 잠시 뒤 다시 여세요.');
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
      focusDocument,
    );
    const form = shade.querySelector<HTMLFormElement>('form')!;
    const number = (name: string, fallback: number) => {
      const value = Number(form.querySelector<HTMLInputElement>(`[name="${name}"]`)!.value);
      return Number.isFinite(value) && value > 0 ? value : fallback;
    };
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      void saveSettings({
        autosave_minutes: Math.round(number('autosave', current.autosave_minutes)),
        history_keep: Math.round(number('keep', current.history_keep)),
        history_days: Math.round(number('days', current.history_days)),
        zoom: number('zoom', current.zoom * 100) / 100,
        marks_default: form.querySelector<HTMLInputElement>('[name="marks"]')!.checked,
      }).then(() => say('설정을 저장했습니다.'));
      close();
    });
    shade.querySelector('.settings-cancel')!.addEventListener('click', close);
    form.querySelector<HTMLInputElement>('input')!.focus();
  }

  /** 상용구를 커서 자리에 — 붙여넣기와 같은 길(CP949 밖 글자 확인 · 여러 줄 = 문단 나누기). */
  function insertSnippet(text: string) {
    if (!view) return say('「상용구」: 문서를 먼저 여세요.');
    if (!caret) return say('상용구를 넣을 자리를 먼저 누르세요.');
    if (!canEdit()) return;
    act(() => insertReviewed(text));
  }

  /** 상용구 창: 넣기 · 고치기 · 지우기 · 새로(설정에 저장 — 모든 탭이 같은 목록). */
  function openSnippets() {
    const list = settings?.snippets ?? [];
    const { shade, close } = openWindow(
      root,
      'snippet-shade',
      `<div class="basis-ask batch-ask"><header><strong>상용구</strong><button type="button" class="snippet-new">새 상용구</button><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><table><tbody>${list
      .map(
        (snippet, index) =>
          `<tr><td><strong>${escapeHtml(snippet.name)}</strong></td><td class="snippet-text">${escapeHtml(snippet.text)}</td><td><button type="button" class="snippet-insert" data-index="${index}">넣기</button><button type="button" class="snippet-edit" data-index="${index}">고치기</button><button type="button" class="snippet-delete" data-index="${index}">지우기</button></td></tr>`,
      )
      .join('')}</tbody></table>${list.length ? '' : '<p>상용구가 없습니다 — 「새 상용구」로 만드세요.</p>'}</div></div>`,
      focusDocument,
    );
    const at = (button: Element) => Number((button as HTMLElement).dataset.index);
    for (const button of shade.querySelectorAll('.snippet-insert')) {
      button.addEventListener('click', () => {
        close();
        insertSnippet(list[at(button)].text);
      });
    }
    for (const button of shade.querySelectorAll('.snippet-delete')) {
      button.addEventListener('click', () => {
        void saveSettings({ snippets: list.filter((_, index) => index !== at(button)) }).then(openSnippets);
      });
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
        const next = index === null ? [...list, { name, text }] : list.map((snippet, k) => (k === index ? { name, text } : snippet));
        void saveSettings({ snippets: next }).then(openSnippets);
      });
      form.querySelector('.snippet-cancel')!.addEventListener('click', () => form.remove());
      shade.querySelector('.batch-body')!.prepend(form);
      form.querySelector<HTMLInputElement>('input')!.focus();
    };
    shade.querySelector('.snippet-new')!.addEventListener('click', () => edit(null));
    for (const button of shade.querySelectorAll('.snippet-edit')) button.addEventListener('click', () => edit(at(button)));
  }

  /** 이전 판 창: 저장이 덮기 전에 남긴 판(새것부터) → 고른 판을 새 탭에서 이름 없는 문서로. */
  async function openHistory(pick?: { done: (index: number | null) => void }) {
    let kept;
    try {
      kept = await editorHistoryList();
    } catch (error) {
      pick?.done(null);
      return fail('이전 판', error);
    }
    if (!kept.length) {
      pick?.done(null);
      return say(`이전 판이 없습니다 — 저장할 때마다 덮기 전 판을 남깁니다(파일마다 최근 ${settings?.history_keep ?? 10}개 · ${settings?.history_days ?? 30}일).`);
    }
    let picked: number | null = null;
    const { shade, close } = openWindow(
      root,
      'history-shade',
      `<div class="basis-ask batch-ask"><header><strong>이전 판</strong><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><p>${pick ? '저장할 때 덮인 판입니다. 「이 판에 견주기」를 누르면 보정 표시가 그 판에 견준 바뀐 글을 보입니다 — 문서는 그대로입니다.' : '저장할 때 덮인 판입니다. 「열기」는 새 탭에 이름 없는 문서로 엽니다 — 원본은 그대로이고, 저장하면 이름을 묻습니다.'}</p><table><thead><tr><th>저장한 때</th><th>크기</th><th></th></tr></thead><tbody>${kept
      .map(
        (item, index) =>
          `<tr><td>${escapeHtml(item.saved)}</td><td>${Math.max(1, Math.round(item.size / 1024)).toLocaleString()} KB</td><td>${pick ? `<button type="button" class="history-pick" data-index="${index}">이 판에 견주기</button>` : `<button type="button" class="history-open" data-index="${index}">열기</button>`}</td></tr>`,
      )
      .join('')}</tbody></table></div></div>`,
      () => {
        focusDocument();
        pick?.done(picked);
      },
    );
    for (const button of shade.querySelectorAll<HTMLButtonElement>('.history-pick')) {
      button.addEventListener('click', () => {
        picked = Number(button.dataset.index);
        close();
      });
    }
    for (const button of shade.querySelectorAll<HTMLButtonElement>('.history-open')) {
      button.addEventListener('click', async () => {
        close();
        try {
          const opened = await editorHistoryOpen(Number(button.dataset.index));
          if (opened) {
            showDocument(opened);
          }
        } catch (error) {
          fail('이전 판 열기', error);
        }
      });
    }
  }

  /** 「이전 판…」 기준: 이전 판 창에서 하나 골라 백엔드가 그 판을 견줄 기준으로 푼다(고른 판 이름 · 취소 = `null`). */
  async function pickHistory(): Promise<string | null> {
    const index = await new Promise<number | null>((done) => void openHistory({ done }));
    if (index === null) return null;
    say('이전 판 여는 중…');
    const name = await editorCompareHistory(index).catch((error) => (fail('이전 판', error), null));
    if (!name) say('');
    return name;
  }

  /** 명령 찾기(⌘K): 툴바 단추 · 「도구」 메뉴를 이름 · 설명으로 거르고 ↑↓ · Enter 로 실행(꺼진 것은 흐리게 · 실행 안 함). */
  function openPalette() {
    const commands = [
      ...[...root.querySelectorAll<HTMLButtonElement>('.editor-toolbar [data-action], .zoom-box [data-action]')].map((button) => ({
        // 메뉴가 열리는 단추의 「▾」는 이름이 아니다 · 아이콘뿐인 단추(문서 배율)는 aria-label.
        label: (button.querySelector('span')?.textContent ?? button.getAttribute('aria-label') ?? button.textContent ?? '').replace(/\s*▾$/, '').trim(),
        hint: button.title,
        enabled: !button.disabled,
        run: () => button.click(),
      })),
      ...TOOLS.map((tool) => ({ label: tool.label, hint: '도구', enabled: Boolean(view), run: tool.run })),
      ...(settings?.snippets ?? []).map((snippet) => ({
        label: `상용구: ${snippet.name}`,
        hint: snippet.text,
        enabled: Boolean(view),
        run: () => insertSnippet(snippet.text),
      })),
    ].filter((command) => command.label);
    const { shade, close } = openWindow(
      root,
      'palette-shade',
      '<div class="palette"><input class="palette-text" type="text" placeholder="명령 이름 · 설명(예: 대비표, 일괄, 원문)" aria-label="명령 찾기"><ul class="palette-list"></ul></div>',
      focusDocument,
    );
    const field = shade.querySelector<HTMLInputElement>('.palette-text')!;
    const list = shade.querySelector<HTMLUListElement>('.palette-list')!;
    let shown: typeof commands = [];
    let active = 0;
    const runAt = (index: number) => {
      const command = shown[index];
      if (!command) return;
      if (!command.enabled) {
        say(`「${command.label}」: 지금은 쓸 수 없습니다(문서를 먼저 여세요).`);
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

  /** 고친 곳 사이 이동(⌘] 다음 · ⌘[ 앞): 고른 기준(기본 「연 뒤 고친 것」)에 견줘 바뀐 문단을 문서 차례로 · 끝에서는 처음으로. */
  async function jumpEdit(forward: boolean) {
    await commit();
    const marks = await editorAmendmentMarks(fromOriginal(), fromFile()).catch(() => null);
    const named = amendBase.value !== '';
    const ids = [...new Set((marks?.paragraphs ?? []).map((mark) => mark.id))]
      .filter((id) => order(id) >= 0)
      .sort((a, b) => order(a) - order(b));
    if (ids.length === 0) {
      say(named ? `${baseName()}에 견줘 바뀐 곳이 없습니다.` : '연 뒤 고친 곳이 없습니다.');
      return;
    }
    const here = caret ? order(caret.paragraph) : forward ? -1 : Number.MAX_SAFE_INTEGER;
    const at = forward
      ? ids.findIndex((id) => order(id) > here)
      : ids.map((id) => order(id) < here).lastIndexOf(true);
    const index = at >= 0 ? at : forward ? 0 : ids.length - 1;
    jumpTo(ids[index]);
    say(`${named ? `${baseName()}에 견줘 바뀐 곳` : '고친 곳'} ${index + 1}/${ids.length}${at < 0 ? (forward ? ' (처음으로 돌아왔습니다)' : ' (끝으로 갔습니다)') : ''}`);
  }

  root.querySelector('.panel-formats')!.addEventListener('click', (event) => {
    const format = (event.target as HTMLElement).closest<HTMLButtonElement>('button[data-format]')
      ?.dataset.format as CharacterFormatDto | undefined;
    if (format) void pageFormat(format);
  });

  // Finder 에서 연 파일: 실행 직후 쌓인 것 한 번 · 이후엔 알림마다.
  async function openPending() {
    try {
      const opened = await editorOpenPending();
      if (!opened) return;
      showDocument(opened);
    } catch (error) {
      fail('열기', error);
    }
  }
  void openPending();
  void listen('open-file', () => void openPending()).catch(() => {});
  // 닫기 · 앱 끝내기: 친 글을 먼저 보내고(고침이 끝날 때까지 기다린다) 바탕에 맡긴다 — 고친 것이 있으면 바탕이 저장을 묻는다.
  const myLabel = getCurrentWindow().label;
  // 일괄 처리 진행: 「n/N · 파일」 + 멈춤.
  const batchBar = document.createElement('div');
  batchBar.className = 'batch-progress';
  batchBar.hidden = true;
  batchBar.innerHTML = '<span></span><button type="button">멈춤</button>';
  batchBar.querySelector('button')!.addEventListener('click', () => {
    void editorBatchStop();
    batchBar.querySelector('span')!.textContent = '멈추는 중(지금 파일을 끝내고)…';
  });
  root.append(batchBar);
  void listen<{ at: number; total: number; file: string }>('batch-progress', (event) => {
    batchBar.hidden = false;
    const line = `일괄 ${event.payload.at + 1}/${event.payload.total} · ${event.payload.file}`;
    batchBar.querySelector('span')!.textContent = shortenPaths(line);
    batchBar.querySelector('span')!.title = line;
  });

  /** 일괄 처리 결과 창: 표 · CSV 로 저장 · 닫기. */
  function showBatch(title: string, header: string[], rows: string[][], csvName: string) {
    const { shade } = openWindow(
      root,
      'batch-shade',
      `<div class="basis-ask batch-ask"><header><strong>${escapeHtml(title)}</strong><button type="button" class="batch-csv">CSV 로 저장</button><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><table><thead><tr>${header
      .map((cell) => `<th>${escapeHtml(cell)}</th>`)
      .join('')}</tr></thead><tbody>${rows
      .map((row) => `<tr>${row.map((cell) => `<td>${escapeHtml(cell)}</td>`).join('')}</tr>`)
      .join('')}</tbody></table></div></div>`,
      focusDocument,
    );
    shade.querySelector('.batch-csv')!.addEventListener('click', async () => {
      const path = await editorSaveCsv(csvName, toCsv([header, ...rows])).catch((error) => (fail('CSV 저장', error), null));
      if (path) say(`저장함: ${path}`);
    });
  }

  /** 번호 다시 매기기: 미리 보기 → 적용(되돌리기 한 번). */
  async function renumber(figures: boolean) {
    if (!view) return;
    await commit();
    const what = figures ? '도면' : '청구항';
    const edits = await editorRenumberPlan(figures);
    if (edits.length === 0) {
      say(`${what} 번호가 이미 차례대로입니다.`);
      return;
    }
    // 최종본 · 보정 명세서: 보정에서는 지운 항 · 도면 번호를 다시 매기지 않는 것이 실무다.
    const amendment = view.paragraphs.some((paragraph) => paragraph.number);
    const { shade, close } = openWindow(
      root,
      'renumber-shade',
      `<div class="basis-ask batch-ask"><header><strong>${what} 번호 다시 매기기 — ${edits.length}곳</strong><button type="button" class="renumber-apply">적용</button><button type="button" class="batch-close">취소</button></header>${
      amendment
        ? `<p class="renumber-warn">최종본(보정) 문서입니다. 보정에서는 지운 ${what}의 번호를 다시 매기지 않고 「삭제」로 남기는 것이 실무입니다. 새로 쓰는 명세서에만 쓰세요.</p>`
        : ''
    }<div class="batch-body"><table><thead><tr><th>바꾸기 전</th><th>바꾼 뒤</th></tr></thead><tbody>${edits
      .map((edit) => {
        const [before, after] = changedPart(edit.before, edit.after);
        return `<tr><td>${escapeHtml(before)}</td><td>${escapeHtml(after)}</td></tr>`;
      })
      .join('')}</tbody></table></div></div>`,
      focusDocument,
    );
    shade.querySelector('.renumber-apply')!.addEventListener('click', () => {
      close();
      void exclusive(`${what} 번호 다시 매기기`, async () => {
        // 미리 보기를 띄운 뒤 글이 바뀌었으면 옛 글로 덮지 않는다.
        if (edits.some((edit) => paragraphOf(edit.id)?.text !== edit.before)) throw { code: 'stale', phase: 'renumber', details: { reason: 'renumber_stale' } };
        return editorReplaceTexts(edits.map((edit) => [edit.id, edit.after]));
      });
    });
  }

  /** 표 창(부호 목록 · 되풀이 문장 · 문서 통계): 제목 · 머리 · 줄(마지막 칸이 문단 id 면 「가기」). */
  function showTable(title: string, header: string[], rows: { cells: string[]; go?: string | null }[], className: string) {
    const withGo = rows.some((row) => row.go);
    const { shade, close } = openWindow(
      root,
      className,
      `<div class="basis-ask batch-ask"><header><strong>${escapeHtml(title)}</strong><button type="button" class="batch-close">닫기</button></header><div class="batch-body"><table><thead><tr>${header
      .map((cell) => `<th>${escapeHtml(cell)}</th>`)
      .join('')}${withGo ? '<th></th>' : ''}</tr></thead><tbody>${rows
      .map(
        (row, index) =>
          `<tr>${row.cells.map((cell) => `<td>${escapeHtml(cell)}</td>`).join('')}${
            withGo ? `<td>${row.go ? `<button type="button" class="table-go" data-index="${index}">가기</button>` : ''}</td>` : ''
          }</tr>`,
      )
      .join('')}</tbody></table></div></div>`,
      focusDocument,
    );
    for (const button of shade.querySelectorAll<HTMLButtonElement>('.table-go')) {
      button.addEventListener('click', () => {
        close();
        jumpTo(rows[Number(button.dataset.index)].go!);
      });
    }
  }

  async function signList() {
    if (!view) return;
    await commit();
    const rows = await editorSignTable();
    if (rows.length === 0) {
      say('부호가 없습니다(상세설명의 「이름(부호)」 · 【부호의 설명】).');
      return;
    }
    showTable(
      `부호 목록 — ${rows.length}개`,
      ['부호', '본문 이름(쓰인 수)', '【부호의 설명】', '쓰인 수'],
      rows.map((row) => ({
        cells: [
          row.sign,
          row.names.map(([name, count]) => `${name}(${count})`).join(' · '),
          row.listed ?? '',
          String(row.count),
        ],
        go: row.first,
      })),
      'sign-shade',
    );
  }

  /** 되풀이 문장: 상세설명에서 두 번 넘게 나온 문장 · 본문이 같은 청구항. */
  async function repeatedList() {
    if (!view) return;
    await commit();
    const found = repeatedSentences(view.paragraphs);
    if (found.length === 0) {
      say('되풀이된 문장이 없습니다(상세설명 20자 넘는 문장 · 청구항 본문).');
      return;
    }
    // 자리 이름: 식별번호(제 것 · 매겨질 것) · 청구항 표제 · 문단 차례.
    const place = (id: string) => {
      const paragraph = paragraphOf(id);
      const number = paragraph?.number ?? planned.get(id);
      if (number) return `【${number}】`;
      if (paragraph && /^\s*【청구항 /.test(paragraph.text)) return paragraph.text.trim();
      return `문단 ${order(id) + 1}`;
    };
    const short = (text: string) => (Array.from(text).length > 70 ? `${Array.from(text).slice(0, 70).join('')}…` : text);
    showTable(
      `되풀이 문장 — ${found.length}개`,
      ['문장', '횟수', '나온 곳'],
      found.map((item) => ({
        cells: [item.claim ? `(청구항 본문) ${short(item.text)}` : short(item.text), String(item.at.length), item.at.map(place).join(', ')],
        go: item.at[0],
      })),
      'repeated-shade',
    );
  }

  /** 도움말: 기능 투어 목록 · 단축키 모음. */
  function openHelp() {
    // 도움말을 열었으면 처음 실행 권유는 할 일을 다 했다.
    root.querySelector<HTMLButtonElement>('.tour-invite-close')?.click();
    openTourList(root, showShortcuts, focusDocument);
  }
  const showShortcuts = () =>
    showTable('단축키 모음', ['단축키', '하는 일'], SHORTCUTS.map((cells) => ({ cells: cells.map((cell) => osKeys(cell)) })), 'shortcut-shade');

  /** 「도구」 메뉴 · ⌘K 명령 찾기가 함께 쓰는 목록. */
  const TOOLS: { label: string; run: () => void }[] = [
    { label: '청구항 번호 다시 매기기…', run: () => void renumber(false) },
    { label: '도면 번호 다시 매기기…', run: () => void renumber(true) },
    { label: '부호 목록', run: () => void signList() },
    { label: '되풀이 문장 찾기', run: () => void repeatedList() },
    {
      label: '문서 통계',
      run: () => {
        if (!view) return;
        const rows = documentStats(view.paragraphs, view.page_count, claimParents);
        showTable('문서 통계', ['항목', '값'], rows.map((cells) => ({ cells })), 'stats-shade');
      },
    },
    { label: '표준서식으로 고침', run: () => void standardizeFormat() },
    { label: osKeys('다음 고친 곳 (⌘])'), run: () => void jumpEdit(true) },
    { label: osKeys('앞 고친 곳 (⌘[)'), run: () => void jumpEdit(false) },
    { label: '보정 전후 대비표…', run: () => void comparisonTable() },
    { label: '보정서 상태…', run: () => void amendmentStates() },
  ];

  /** 보정서 상태(통특기 최종본 불러오기 「상태 변경」): 보정서마다 제출 · 제외 · 삭제 → 최종본을 바꾸고 다시 연다. */
  async function amendmentStates() {
    let list;
    try {
      list = await editorFinAmendments();
    } catch (error) {
      fail('보정서 상태', error);
      return;
    }
    if (list.length === 0) {
      say('이 최종본에는 보정서가 없습니다.');
      return;
    }
    const changed = await askAmendmentStates(root, list, focusDocument);
    if (changed.length === 0) return;
    try {
      const opened = await editorSetFinAmendments(changed);
      if (opened) {
        showDocument(opened);
        say(`보정서 상태를 바꿨습니다(${changed.length}건). 최종본을 새 기준으로 다시 열었습니다.`);
      }
    } catch (error) {
      fail('보정서 상태', error);
    }
  }

  async function comparisonTable() {
    try {
      // 기준 「연 뒤 고친 것」(기본)은 옛 길 그대로(최종본이 아니면 백엔드가 알린다) · 그 밖에는 고른 기준.
      const picked = amendBase.value;
      const base = picked === '' ? undefined : picked === 'history' ? 'file' : picked;
      const path = await editorExportComparisonTable(base, base ? baseName() : undefined);
      if (path) say(`보정 전후 대비표를 저장했습니다. ${path}`);
    } catch (error) {
      fail('대비표', error);
    }
  }

  async function runBatch(kind: 'generate' | 'check') {
    try {
      if (kind === 'generate') {
        const rows = await editorBatchGenerate();
        if (!rows) return;
        const count = (status: string) => rows.filter((row) => row.status === status).length;
        say(`폴더 HLT 만들기 — 만듦 ${count('만듦')} · 있음 ${count('있음')} · 실패 ${count('실패')}${count('멈춤') ? ` · 멈춤 ${count('멈춤')}` : ''}`);
        showBatch('폴더 HLT 만들기', ['파일', '결과', '내용'], rows.map((row) => [row.file, row.status, row.detail]), 'HLT 만들기.csv');
      } else {
        const rows = await editorBatchCheck();
        if (!rows) return;
        const total = (row: (typeof rows)[number]) => Object.values(row.counts).reduce((sum, n) => sum + (n ?? 0), 0);
        say(`폴더 제출 전 점검 — ${rows.length}개 파일 · 걸린 파일 ${rows.filter((row) => total(row) > 0).length}`);
        showBatch(
          '폴더 제출 전 점검',
          ['파일', ...SUBMIT_GROUPS.map(([, name]) => name.replace(/\(.*\)$/, '')), '합계', '열지 못함'],
          rows.map((row) => [row.file, ...SUBMIT_GROUPS.map(([kind]) => String(row.counts[kind] ?? 0)), String(total(row)), row.error ?? '']),
          '제출 전 점검.csv',
        );
      }
    } catch (error) {
      fail('일괄', error);
    } finally {
      batchBar.hidden = true;
    }
  }

  // 메뉴 막대(한국어): 항목 id 가 할 일 — 툴바 단추 · 도구 · 일괄 · 도움말 · 가기 · 명령 찾기.
  void listen<string>('menu-action', (event) => {
    const id = event.payload;
    const needDocument = (name: string) => say(`「${name}」: 문서를 먼저 여세요.`);
    if (id.startsWith('action:')) {
      const button = root.querySelector<HTMLButtonElement>(`[data-action="${id.slice(7)}"]`);
      if (!button) return;
      if (button.disabled) needDocument(button.title.split(' — ')[0]);
      else button.click();
    } else if (id.startsWith('tool:')) {
      const tool = TOOLS.find((each) => each.label === id.slice(5));
      if (!view) needDocument(id.slice(5));
      else tool?.run();
    } else if (id === 'batch:generate' || id === 'batch:check') void runBatch(id === 'batch:generate' ? 'generate' : 'check');
    else if (id === 'help:tours') openHelp();
    else if (id === 'help:shortcuts') showShortcuts();
    else if (id === 'palette') openPalette();
    else if (id === 'go') {
      if (view) void go();
      else needDocument('가기');
    }
  });

  // 처음 실행: 기능 투어를 한 번 권한다(보거나 닫으면 다시 안 묻는다).
  const toured = (() => {
    try {
      return localStorage.getItem(TOUR_SEEN) === '1';
    } catch {
      return true;
    }
  })();
  if (!toured) {
    const invite = document.createElement('div');
    invite.className = 'tour-invite';
    invite.innerHTML = '<span>처음이세요? 화면을 차례로 짚어 주는 기능 투어를 볼 수 있습니다.</span><button type="button" class="tour-invite-go">투어 보기</button><button type="button" class="tour-invite-close">닫기</button>';
    const done = () => {
      invite.remove();
      try {
        localStorage.setItem(TOUR_SEEN, '1');
      } catch {
        // 저장 못 해도 이번엔 닫는다.
      }
    };
    invite.querySelector('.tour-invite-go')!.addEventListener('click', () => {
      done();
      runTour(root, TOURS[0]);
    });
    invite.querySelector('.tour-invite-close')!.addEventListener('click', done);
    root.append(invite);
  }

  // 업데이트 뒤 첫 실행: 그 사이 판들의 릴리스 노트를 한 번 보인다(못 받으면 조용히 건너뛴다).
  void (async () => {
    const updated = await takeUpdatedFrom().catch(() => null);
    if (!updated) return;
    let html = '';
    try {
      const response = await fetch(RELEASES_URL, { headers: { Accept: 'application/vnd.github+json' } });
      if (!response.ok) return;
      html = releaseNotesHtml((await response.json()) as Release[], updated.from, updated.to);
    } catch {
      return;
    }
    if (!html) return;
    openWindow(
      root,
      'release-notes-shade',
      `<div class="basis-ask batch-ask release-notes"><header><strong>서안 ${escapeHtml(updated.to)} 새 기능</strong><button type="button" class="batch-close">닫기</button></header><div class="batch-body">${html}</div></div>`,
      focusDocument,
    );
  })();

  void listen<string>('close-requested', async (event) => {
    if (event.payload !== myLabel) return;
    await settle();
    try {
      await editorClose();
    } catch (error) {
      fail('저장', error);
    }
  }).catch(() => {});

  // 열기 · 불러오기 · 원문: 단추와 놓기가 같은 뒤처리를 탄다(고르는 쪽만 다르다).
  async function openDocument(pick: () => Promise<EditorViewDto | null>) {
    say('여는 중…');
    try {
      const opened = await pick();
      if (opened) {
        showDocument(opened);
      } else say('');
    } catch (error) {
      fail(`열기`, error);
    }
  }
  async function importDocument(pick: () => ReturnType<typeof editorImport>) {
    say('HLT 만드는 중…');
    try {
      const result = await pick();
      let opened = result.view;
      if (result.review.length > 0) {
        say('쓸 수 없는 글자 확인 중…');
        const choices = await reviewCp949(root, result.review, 'Word · XML 불러오기');
        say(choices ? 'HLT 만드는 중…' : '');
        opened = await editorImportFinish(choices);
      }
      if (opened) {
        showDocument(opened);
      } else say('');
    } catch (error) {
      fail('HLT 만들기', error);
    }
  }
  const READING = '원문을 읽는 중입니다…';
  /** 원문을 걸어 연다(큰 PDF 는 몇 초 걸린다 — 명령이 비동기라 화면은 그대로 쓸 수 있고, 그 사이 문서가 바뀌었으면 결과를 버린다). */
  async function showSource(load: () => Promise<SourceDto | null>) {
    const mine = ++sourceLoading;
    loadsPending += 1;
    say(READING);
    try {
      const source = await load();
      if (mine !== sourceLoading) {
        // 늦게 온 결과는 버린다 — 안내를 걷고, 아무도 안 기다리면 Rust 에 남은 것도 비운다.
        if (status.textContent === READING) say('');
        if (loadsPending === 1 && !sourceSync.shown) void editorSourceClose().catch(() => {});
        return;
      }
      if (!source) return say('');
      const pdf = source.pages !== null && source.pages_with_text !== null && source.pages_with_text * 2 < source.pages
        ? `${source.pages}쪽 중 ${source.pages_with_text}쪽에서만 글을 읽었습니다`
        : '';
      sourceInfo = { name: source.name, pdf };
      sourcePane.hidden = false;
      root.classList.add('with-source');
      sourceSync.open(source.alignment);
      if (view && source.alignment.revision !== view.revision) void sourceAlign.now();
      const sentence = source.alignment.pairs.filter((pair) => pair.grade === 'sentence').length;
      say(`원문 ${source.name} — 문장 짝 ${sentence} · 문단만 ${source.alignment.pairs.length - sentence} · 손 고정 ${source.pins}`);
    } catch (error) {
      if (mine === sourceLoading) fail('원문 열기', error);
      else if (status.textContent === READING) say('');
    } finally {
      loadsPending -= 1;
    }
  }
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
  installDrop(root, sourcePane, async (route, path) => {
    // 단추와 같게: 쪽 위에서 친 글을 먼저 보낸다.
    await commit();
    if (route === 'open') await openDocument(() => editorOpenDropped(path));
    else if (route === 'import') await importDocument(() => editorImportDropped(path));
    else if (route === 'source') {
      await showSource(() => editorSourceLoad(path));
    } else say(`열 수 없는 파일입니다 — ${fileName(path)}`);
  });

  root.addEventListener('click', async (event) => {
    const action = (event.target as HTMLElement).closest<HTMLButtonElement>('button[data-action]')
      ?.dataset.action;
    // 쪽 위에서 친 글을 먼저 보낸다(저장 · 제출 · 찾기가 옛 글을 보지 않게).
    if (action && WRITES_FILE.has(action)) await settle();
    else if (action && action !== 'undo' && action !== 'redo') await commit();
    switch (action) {
      case 'marks': {
        showMarks = !showMarks;
        q<HTMLButtonElement>('[data-action="marks"]').setAttribute('aria-pressed', String(showMarks));
        for (const index of pages.keys()) redraw(index);
        paint();
        break;
      }
      case 'amend-marks': {
        showAmend = !showAmend;
        q<HTMLButtonElement>('[data-action="amend-marks"]').setAttribute('aria-pressed', String(showAmend));
        if (showAmend) await refreshAmend(true);
        else {
          amendMarks = new Map();
          for (const index of pages.keys()) redraw(index);
          paint();
          say('');
        }
        break;
      }
      case 'basis': {
        try {
          const basis = await editorAmendmentBasis(fromOriginal());
          if (!basis) {
            say('보정 근거는 최종본(.fin)으로 연 문서에서만 찾을 수 있습니다.');
            break;
          }
          if (basis.length === 0) {
            say('청구항에 새로 넣은 말이 없습니다.');
            break;
          }
          const action = await askBasis(root, basis, {
            go: (number) => {
              const target = view?.paragraphs.find((paragraph) => paragraph.number === number);
              if (target) jumpTo(target.id);
              return Boolean(target);
            },
            closed: focusDocument,
          });
          if (action?.kind === 'copy') {
            await navigator.clipboard.writeText(action.text);
            say('보정 근거 초안을 복사했습니다 — 의견서에 붙여 넣으세요.');
          } else if (action?.kind === 'opinion') {
            // 이 탭에 문서가 있으면 새 탭으로 연다(null) — 빈 탭이면 여기서.
            const opened = await editorNewOpinion(action.text);
            if (opened) {
              showDocument(opened);
            }
          }
        } catch (error) {
          fail('보정 근거', error);
        }
        break;
      }
      case 'new-tab':
        await editorNewTab().catch((error) => fail(NEW_TAB, error));
        break;
      case 'open-read-only': {
        try {
          const opened = await editorOpenReadOnly();
          if (opened) {
            showDocument(opened);
          }
        } catch (error) {
          fail('읽기 전용으로 열기', error);
        }
        break;
      }
      case 'history':
        await openHistory();
        break;
      case 'settings':
        openSettings();
        break;
      case 'snippets':
        openSnippets();
        break;
      case 'sequence-list':
        await insertSequenceListing();
        break;
      case 'zoom-in':
      case 'zoom-out':
      case 'zoom-reset':
        await zoomBy(action === 'zoom-reset' ? 0 : action === 'zoom-out' ? -1 : 1);
        break;
      case 'open':
        await openDocument(editorOpen);
        break;
      case 'new-spec': {
        const asked = await askSpecification(root);
        if (!asked) break;
        say('명세서 만드는 중…');
        try {
          const opened = await editorNewSpecification(asked.kind, asked.options);
          if (opened) {
            showDocument(opened);
          } else say('');
        } catch (error) {
          fail('새 명세서', error);
        }
        break;
      }
      case 'new-opinion': {
        say('의견서 만드는 중…');
        try {
          const opened = await editorNewOpinion();
          if (opened) {
            showDocument(opened);
          } else say('');
        } catch (error) {
          fail('새 의견서', error);
        }
        break;
      }
      case 'pinned': {
        if (pinned.shown) {
          pinnedWanted = false;
          hidePinned();
          void saveSettings({ pinned_on: false });
        } else {
          pinnedWanted = true;
          showPinned();
          void saveSettings({ pinned_on: true });
        }
        break;
      }
      case 'source': {
        if (!sourcePane.hidden) {
          closeSource();
          break;
        }
        // 이 문서에 기억된 원문이 있으면 고르기 창 없이 바로.
        await showSource(async () => {
          const remembered = await editorSourceRemembered().catch(() => null);
          return remembered ? editorSourceLoad(remembered) : editorSourcePick();
        });
        break;
      }
      case 'new-menu': {
        const menu = await Menu.new({
          items: [
            { text: '새 의견서', action: () => q<HTMLButtonElement>('[data-action="new-opinion"]').click() },
            { text: '새 명세서…', action: () => q<HTMLButtonElement>('[data-action="new-spec"]').click() },
            { text: '워드/XML로 HLT 만들기…', action: () => q<HTMLButtonElement>('[data-action="import"]').click() },
            { text: NEW_TAB, accelerator: 'CmdOrCtrl+T', action: () => q<HTMLButtonElement>('[data-action="new-tab"]').click() },
          ],
        });
        await menu.popup();
        break;
      }
      case 'help': {
        openHelp();
        break;
      }
      case 'tools': {
        const menu = await Menu.new({
          items: [
            ...TOOLS.map((tool) => ({ text: tool.label, action: tool.run })),
            { text: `${liveWanted ? '✓ ' : ''}상시 점검 표시`, action: () => void saveSettings({ live_checks: !liveWanted }) },
          ],
        });
        await menu.popup();
        break;
      }
      case 'batch': {
        const menu = await Menu.new({
          items: [
            { text: '폴더 HLT 만들기…', action: () => void runBatch('generate') },
            { text: '폴더 제출 전 점검…', action: () => void runBatch('check') },
          ],
        });
        await menu.popup();
        break;
      }
      case 'import':
        await importDocument(editorImport);
        break;
      case 'save':
      case 'save-as': {
        try {
          const path = await (action === 'save' ? editorSave() : editorSaveAs());
          // 읽기 전용 문서의 사본을 만들었으면 그 사본을 고치는 문서가 됐다 — 고칠 수 있게 화면을 다시 받는다.
          if (path && action === 'save-as' && view?.read_only) layout(await editorView(), true);
          if (path) {
            unsavedSince = 0;
            say(`저장함: ${path}`);
            stamp();
          }
        } catch (error) {
          fail(`저장`, error);
        }
        break;
      }
      case 'close-document': {
        try {
          if (await editorCloseDocument()) clearDocument();
        } catch (error) {
          fail('문서 닫기', error);
        }
        break;
      }
      case 'pdf': {
        try {
          const path = await editorPrintPdf();
          if (path) say(`PDF: ${path}`);
        } catch (error) {
          fail(`PDF`, error);
        }
        break;
      }
      case 'docx': {
        try {
          const path = await editorExportDocx();
          if (path) say(`Word: ${path}`);
        } catch (error) {
          fail(`Word`, error);
        }
        break;
      }
      case 'fin': {
        let notice = '';
        try {
          const all = await editorSubmissionChecks();
          // 대표도가 없는 출원도 있다 — 막지 않고 다 만든 뒤 알림만.
          notice = all.some((issue) => issue.kind === 'representative_missing') ? ' · 알림: 【대표도】가 없습니다(없는 출원이면 괜찮습니다)' : '';
          const issues = all.filter((issue) => issue.kind !== 'representative_missing');
          if (issues.length > 0 && !(await submitReview(issues))) {
            say('제출파일 만들기를 멈췄습니다 — 고친 뒤 다시 누르세요.');
            break;
          }
        } catch (error) {
          fail('제출 전 점검', error);
          break;
        }
        // 점검 창이 떠 있는 동안 친 글(누르며 끝난 한글 조합 포함)도 담는다 · 거절된 글이 있으면 만들지 않는다.
        if (!(await settle())) break;
        say('제출파일 만드는 중…');
        try {
          const path = await editorExportFin();
          say(path ? `제출파일: ${path}${notice}` : '');
          if (path) stamp();
        } catch (error) {
          fail('제출파일', error);
        }
        break;
      }
      case 'review': {
        if (!canEdit()) break;
        try {
          const report = await editorReadReview();
          if (!report) break;
          if (report.proposals.length === 0 && report.notes.length === 0 && report.figures.length === 0) {
            say('보고서에서 보정안(「보정안」 표의 【청구항】)과 오기 정정 문장을 찾지 못했습니다.');
            break;
          }
          leftButton.hidden = true;
          const picked = await askReview(root, report, { find: (note) => void findIn(note.wrong, note.paragraphs), closed: focusDocument });
          if (!picked) break;
          let outcome: ReviewOutcomeDto | null = null;
          await structural('보정안 불러오기', async () => {
            const done = await editorApplyReview(picked.claims, picked.tracked, picked.notes);
            outcome = done.outcome;
            return { next: done.view, caret: null };
          });
          if (outcome) say(reviewSummary(outcome, report.figures.length));
          // 걸지 않은 정정 가운데 아직 그 자리에 남은 것 → 「남은 오기 N곳」.
          const skipped = report.notes.filter((note) => !picked.notes.some((p) => p.wrong === note.wrong && p.paragraphs.join() === note.paragraphs.join()));
          leftNotes = [];
          let places = 0;
          for (const note of skipped) {
            setScope(note.paragraphs);
            const count = byNumbers(await editorFind(note.wrong, null)).length;
            if (count > 0) leftNotes.push(note);
            places += count;
          }
          setScope(null);
          leftAt = 0;
          leftButton.textContent = `남은 오기 ${places}곳`;
          leftButton.hidden = leftNotes.length === 0;
        } catch (error) {
          fail('보정안', error);
        }
        break;
      }
      case 'amend': {
        // 통특기와 같게: 최종본에서만 · 고친 것이 없으면 「변경된 내용이 없습니다.」 · 끝나면 읽기 전용 보정서.
        try {
          const issues = await editorClaimIssues();
          if (issues.length > 0 && !(await reviewCitations(issues))) {
            say('보정서 만들기를 멈췄습니다 — 청구항 인용을 고친 뒤 다시 누르세요.');
            break;
          }
          if (!(await settle())) break;
          say('보정서 만드는 중…');
          const done = await editorExportAmendment();
          if (done) {
            stamp();
            say(`보정서(${done.order}차) 생성작업을 완료하였습니다. 보정서 ${done.dta} · 최종본 갱신 ${done.fin}${done.view ? ` · 보기 ${done.view}` : ''} · 다시 만들려면 「보정서 상태…」에서 이 보정서를 제외하거나 삭제하세요`);
          } else say('');
        } catch (error) {
          fail('보정서', error);
        }
        break;
      }
      case 'undo':
      case 'redo':
        await history(action);
        break;
      case 'align-justified':
      case 'align-center':
      case 'align-left':
      case 'align-right': {
        if (!caret || !canEdit()) {
          say('정렬: 쪽에서 문단을 먼저 누르세요.');
          break;
        }
        if (inCell(caret.paragraph)) break;
        const align = action.slice('align-'.length) as Alignment;
        await structural('정렬', async () => ({ next: await editorSetAlignment(chosenParagraphs(), align), caret: null }));
        break;
      }
      case 'indent':
      case 'outdent': {
        if (!caret || !canEdit()) {
          say('들여쓰기: 쪽에서 문단을 먼저 누르세요.');
          break;
        }
        if (inCell(caret.paragraph)) break;
        const step = action === 'indent' ? BODY_INDENT : -BODY_INDENT;
        await structural(action === 'indent' ? '들여쓰기' : '들여쓰기 취소', async () => ({
          next: await editorShiftIndent(chosenParagraphs(), step),
          caret: null,
        }));
        break;
      }
      case 'math':
        openFigure('math');
        break;
      case 'chem':
        openFigure('chemistry');
        break;
      case 'table':
        void insertTable();
        break;
      case 'find': {
        const bar = q<HTMLElement>('.find-bar');
        bar.hidden = !bar.hidden;
        if (!bar.hidden) q<HTMLInputElement>('.find-text').focus();
        break;
      }
      case 'find-close':
        q<HTMLElement>('.find-bar').hidden = true;
        setScope(null);
        break;
      case 'find-unscope':
        setScope(null);
        break;
      case 'find-next':
        await findNext();
        break;
      case 'replace-one': {
        // 쪽 위에 보여 준 결과만 바꾼다 — 아직 안 보여 줬으면(조건 · 판이 바뀌었으면) 먼저 찾아 보여 준다.
        const current = found[foundAt];
        if (!showing(current)) {
          await findNext();
          break;
        }
        const replacement = replaceText();
        const format = replaceFormat();
        const pattern = regexPattern();
        // 서식만 바꾸면(바꿀 글 비움) 글 길이 그대로 · 정규식은 바꾼 글 길이를 모르니 그 자리에서 다시 찾는다.
        const length = pattern ? 0 : replacement === '' && format !== 'keep' ? current!.end - current!.start : Array.from(replacement).length;
        const done = await exclusive(
          '바꾸기',
          () => editorReplace([current!], replacement, format, pattern),
          () => (caret = anchor = { paragraph: current!.paragraph_id, offset: current!.start + length }),
        );
        if (done) await findNext();
        break;
      }
      case 'replace-all': {
        // 찾은 자리가 그대로인 동안 바꾼다 — 찾고 나서 친 글이 자리를 밀지 않게 찾기도 붙든 안에서 한다.
        let count = 0;
        const done = await exclusive(
          '모두 바꾸기',
          async () => {
            const all = await editorFind(...findArgs()).then(scoped, (error) => (findFailed(error), null));
            count = all?.length ?? -1;
            return all?.length ? editorReplace(all, replaceText(), replaceFormat(), regexPattern()) : view!;
          },
          () => {
            foundKey = '';
            foundAt = -1;
            anchor = caret;
          },
        );
        if (done && count >= 0) countLabel.textContent = count ? `${rangeName()}${count}곳 바꿈` : '찾는 것이 없습니다';
        break;
      }
      case 'figure-draw': {
        // 구조식 그리기 판(JSME): 그리면 Molfile 이 입력 칸으로 들어가 RDKit 으로 다시 그린다(출력 모양은 SMILES 입력과 같다).
        drawer.hidden = false;
        if (!drawerOpen) {
          drawerOpen = true;
          try {
            await openStructureDrawer(drawer, (molfile) => {
              figureInput.value = molfile;
              void preview();
            });
          } catch (error) {
            figureError.textContent = String(error instanceof Error ? error.message : error);
          }
        }
        break;
      }
      case 'figure-read': {
        const picture = await clipboardPicture();
        if (picture) await readFormula(picture);
        else figureNote.textContent = '클립보드에 그림이 없습니다 — 수식을 화면 캡처로 복사한 뒤 다시 누르세요';
        break;
      }
      case 'figure-bold': {
        const { selectionStart: from, selectionEnd: to, value } = figureInput;
        if (from === to) break;
        figureInput.setRangeText(`\\boldsymbol{${value.slice(from, to)}}`, from, to, 'select');
        figureInput.focus();
        void preview();
        break;
      }
      case 'figure-cancel':
        reading++;
        dialog.hidden = true;
        focusDocument();
        break;
      case 'figure-insert': {
        if (!figure || !caret) break;
        const width = Number(figureWidth.value);
        const height = Number(figureHeight.value);
        const after = caret.paragraph;
        const kind = figureKind;
        const svg = figure.svg;
        reading++;
        dialog.hidden = true;
        focusDocument();
        await exclusive(kind === 'math' ? '수식 넣기' : '화학식 넣기', async () =>
          editorInsertFigure(after, kind, await rasterize(svg, width, height), width, height),
        );
        break;
      }
    }
  });
}

/** 문단부호 ↵ (pt): 줄 윗변에서 글자 바닥선까지(12pt 바탕체) · 그림 크기. */
const BASELINE = 9.8;
const MARK_WIDTH = 7;
const MARK_HEIGHT = 6;
const PARAGRAPH_MARK =
  '<svg viewBox="0 0 7 6" width="100%" height="100%" aria-hidden="true"><path d="M6.2 0.4V4.6H1.2M2.8 3.1 1.1 4.6 2.8 6" fill="none" stroke="currentColor" stroke-width="0.8" stroke-linecap="round" stroke-linejoin="round"/></svg>';
