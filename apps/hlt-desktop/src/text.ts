// 화면과 떨어진 글 다루기: HTML 막음 · CSV · 식별항목 이름과 번호 · 가기 대상 · 보정 근거 초안.
import type { ClaimBasisDto } from './contracts';

/** 글 → HTML 안에 넣어도 되는 글(따옴표까지). */
export function escapeHtml(text: string): string {
  return text.replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[ch]!);
}

/** 상태 줄은 한 줄이라 긴 경로가 정작 상태를 밀어낸다 — 경로는 파일 이름만 남긴다(전체는 마우스를 올리면). */
export function shortenPaths(text: string): string {
  return text.replace(/(^|[\s(「'"])((?:[A-Za-z]:)?[\\/](?=[^\s\\/])(?:[^\\/·\n]*[\\/])+)/g, '$1');
}

/** 표 → CSV(칸마다 따옴표 · 안의 따옴표는 둘로). */
export function toCsv(rows: string[][]): string {
  return rows.map((row) => row.map((cell) => `"${cell.replace(/"/g, '""')}"`).join(',')).join('\r\n');
}

/** 붙여넣을 글: 줄 끝을 `\n` 하나로(워드의 줄 바꿈 · PDF 의 쪽 나눔 글자 포함) · HLT 가 못 담는 제어 글자는 뺀다. */
export function pastedText(text: string): string {
  return text
    .replace(/\r\n?/g, '\n')
    .replace(/\n?[\v\f]\n?/g, '\n')
    .replace(/[\x00-\x08\x0e-\x1f\x7f]/g, '');
}

/** CP949 에 없을 수도 있는 글자(ASCII · 한글 음절 · 호환 자모 밖) — 있을 때만 바탕에 물어본다. */
export const CP949_SUSPECT = /[^\x00-\x7F\uAC00-\uD7A3\u3131-\u318E]/;

/** 통특기 우클릭 「식별항목」 종류(NKEditor.exe 리소스 차례). */
export const ITEM_KINDS = ['도', '표', '청구항', '수학식', '화학식', '반응식', '참고도', '실시예'];

/** 표준식별항목(번호 없는 표제 · 작성지침 차례 — core `kipo_rules::ORDER` 와 같은 차례 · 【서열목록】은 「서열목록 넣기」로). */
export const STANDARD_HEADINGS = [
  '발명의 설명',
  '발명의 명칭',
  '기술분야',
  '발명의 배경이 되는 기술',
  '선행기술문헌',
  '특허문헌',
  '비특허문헌',
  '발명의 내용',
  '해결하려는 과제',
  '과제의 해결 수단',
  '발명의 효과',
  '도면의 간단한 설명',
  '발명을 실시하기 위한 구체적인 내용',
  '산업상 이용가능성',
  '부호의 설명',
  '수탁번호',
  '청구범위',
  '요약서',
  '요약',
  '대표도',
  '색인어',
  '도면',
];

/** 표제 이름을 표준 이름으로(고안 → 발명 · 옛 이름 → 새 이름). */
export function standardName(name: string): string {
  const plain = name.replace(/고안/g, '발명');
  return (
    ({ 특허청구범위: '청구범위', 실용신안등록청구범위: '청구범위', 배경기술: '발명의 배경이 되는 기술', '해결하고자 하는 과제': '해결하려는 과제' } as Record<string, string>)[plain] ??
    plain
  );
}

/** 「3, 5-7」 → ['3', '5', '6', '7'] · 틀리면 null. 범위는 숫자만(번호 1000 개까지). */
export function parseNumbers(text: string): string[] | null {
  const out: string[] = [];
  for (const part of text.split(',').map((piece) => piece.trim()).filter(Boolean)) {
    const range = part.match(/^(\d+)\s*-\s*(\d+)$/);
    if (range) {
      const [from, to] = [Number(range[1]), Number(range[2])];
      if (to < from || to - from > 1000) return null;
      for (let n = from; n <= to; n += 1) out.push(String(n));
    } else if (/^[A-Za-z0-9]+$/.test(part)) out.push(part);
    else return null;
  }
  return out.length ? out : null;
}

/** ⌘G 가기 대상 문단 id: 청구항(「청구항 7」 · 「제7항」 · 「7항」) · 도(「도 3a」) · 식별번호(「49」 · 「【0049】」) · 표제 이름. */
export function goTarget(
  text: string,
  paragraphs: { id: string; text: string; wipo_id: number | null; number?: string | null }[],
): string | null {
  const query = text.trim().replace(/\s+/g, ' ');
  const heading = (label: string) => paragraphs.find((p) => p.text.trim().replace(/\s+/g, ' ') === `【${label}】`)?.id ?? null;
  const claim = /^(?:청구항 ?|제 ?)?(\d+)(?: ?항)?$/.exec(query);
  if (claim && (/청구항|항/.test(query))) return heading(`청구항 ${claim[1]}`);
  const figure = /^도 ?(\d+[a-zA-Z]?)$/.exec(query);
  if (figure) return heading(`도 ${figure[1]}`);
  const number = /^[【[]?(\d{1,4})[】\]]?$/.exec(query);
  if (number) {
    const four = number[1].padStart(4, '0');
    const isHeading = (p: { text: string }) => /^\s*【[^】]+】\s*$/.test(p.text);
    return (
      paragraphs.find((p) => p.number === four)?.id ??
      paragraphs.find((p) => p.wipo_id === Number(four) && !isHeading(p))?.id ??
      null
    );
  }
  return query ? heading(query.replace(/^【|】$/g, '')) : null;
}

/** 이어진 번호를 범위로(【0070】~【0076】 · 도 9~13) — 숫자가 아닌 번호(3a)는 따로. */
function ranges(items: string[], wrap: (item: string) => string): string {
  const sorted = [...new Set(items)].sort((a, b) => (parseInt(a, 10) || 0) - (parseInt(b, 10) || 0) || a.localeCompare(b));
  const out: string[] = [];
  for (let i = 0; i < sorted.length; ) {
    let j = i;
    while (j + 1 < sorted.length && /^\d+$/.test(sorted[j]) && /^\d+$/.test(sorted[j + 1]) && Number(sorted[j + 1]) === Number(sorted[j]) + 1) j += 1;
    out.push(j > i ? `${wrap(sorted[i])}~${wrap(sorted[j])}` : wrap(sorted[i]));
    i = j + 1;
  }
  return out.join(', ');
}

/** 숫자 끝 읽기의 받침으로 고른 조사(1 일 → 은 · 2 이 → 는 · 10 십 → 은). */
const topic = (number: number) => ('2459'.includes(String(number).slice(-1)) ? '는' : '은');

/** 보정 근거 초안(실제 의견서 「보정 근거」 꼴): 청구항마다 근거 단락 · 도면 한 문장 + 단락 인용 줄 · 끝 문장. */
export function basisDraft(basis: ClaimBasisDto[]): string {
  const lines: string[] = [];
  for (const claim of basis) {
    const hits = claim.phrases.flatMap((phrase) => phrase.hits);
    const subject = claim.added
      ? `새로 추가한 청구항 ${claim.claim}${topic(claim.claim)}`
      : `청구항 ${claim.claim}의 보정 사항(${claim.phrases.map((phrase) => `“${phrase.text}”`).join(', ')})은`;
    if (hits.length === 0) {
      lines.push(`${subject} (근거 단락을 고르지 않았습니다 — 직접 쓰세요.)`);
      continue;
    }
    const figures = hits.flatMap((hit) => hit.figures);
    const where = `단락 ${ranges(hits.map((hit) => hit.number), (n) => `【${n}】`)}${figures.length ? ` 및 도 ${ranges(figures, (n) => n)}` : ''}`;
    lines.push(`${subject} 원출원 명세서의 ${where}에 기재된 내용에 근거한 것입니다.`);
    const quoted = new Set<string>();
    for (const hit of hits) {
      if (quoted.has(hit.number)) continue;
      quoted.add(hit.number);
      lines.push(`- 【${hit.number}】: "${hit.quote}"`);
    }
    lines.push('');
  }
  lines.push('따라서 본 보정은 신규사항 추가에 해당하지 않습니다.');
  return lines.join('\n');
}

/** 앞뒤가 같은 글에서 바뀐 곳만 앞뒤 조금(번호 다시 매기기 미리 보기). */
export function changedPart(before: string, after: string): [string, string] {
  const a = Array.from(before);
  const b = Array.from(after);
  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head += 1;
  let tail = 0;
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail += 1;
  const from = Math.max(0, head - 8);
  const cut = (chars: string[]) => `${from > 0 ? '…' : ''}${chars.slice(from, chars.length - tail + 8).join('')}${tail > 8 ? '…' : ''}`;
  return [cut(a), cut(b)];
}
