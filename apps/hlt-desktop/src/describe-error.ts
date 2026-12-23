/** 바탕(러스트) 오류 → 상태 줄에 보일 한국어 한 줄. 모르는 까닭은 코드 그대로 보인다. */
export function describe(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'phase' in error) {
    const value = error as { code?: string; phase?: string; details?: Record<string, string> };
    const reason = value.details?.reason;
    const plain: Record<string, string> = {
      heading_paragraph: '표제(【 】) 문단이 걸려 있어 할 수 없습니다',
      table_paragraph: '표 문단이 걸려 있어 할 수 없습니다',
      heading_indent: '식별항목 표제는 들여쓸 수 없습니다(저장할 때 들여쓰기 0 으로 맞춰집니다)',
      'table_skipped:last_row': '표의 마지막 줄은 지울 수 없습니다(표를 없애려면 「표 지우기」)',
      'table_skipped:last_column': '표의 마지막 칸은 지울 수 없습니다(표를 없애려면 「표 지우기」)',
      'table_skipped:cell_contains_image': '그림이 든 칸은 지울 수 없습니다',
      'table_skipped:merge_crosses_boundary': '다른 합친 칸에 걸쳐 있어 합칠 수 없습니다',
      'table_skipped:not_merged': '합친 칸이 아닙니다',
      'table_skipped:size_limit': '표는 200줄 · 40칸까지입니다',
      'table_skipped:index_out_of_range': '표 밖의 자리입니다',
      'table_skipped:no_change': '바뀐 것이 없습니다',
      amendment_empty: '변경된 내용이 없습니다',
      amendment_needs_final: '최종본(.fin)으로 연 문서나 저장한 문서파일(.HLT)에서 보정서를 만듭니다',
      fin_states_need_final: '보정서 상태는 최종본(.fin)으로 연 문서에서 바꿉니다',
      amendment_table_empty: '견줄 보정 전 상태가 없거나 바뀐 곳이 없습니다(최종본으로 연 문서에서 고친 뒤 쓰세요)',
      amendment_table_no_base: '고른 기준으로는 대비표를 만들 수 없습니다 — 「다른 파일…」이나 「이전 판…」을 다시 고르거나, 최종본(.fin)으로 연 문서에서 쓰세요',
      item_missing: '그 번호의 식별항목이 없습니다',
      open_elsewhere: '그 파일은 다른 탭에 열려 있습니다 — 그 탭에서 저장하거나 닫은 뒤 하세요',
      read_only_save: '읽기 전용으로 연 문서입니다 — 「다른 이름으로 저장」으로 사본을 만드세요',
      history_none: '이전 판이 없습니다',
      picture_unreadable: '이 워드에는 서안이 읽지 못하는 그림(EMF 등)이 있어 HLT 로 만들 수 없습니다. 그림을 PNG · JPG 로 바꾼 KIPO 포맷 워드로 다시 시도하세요.',
      sequence_not_st26: 'ST.26(XML) 서열목록 파일이 아닙니다 — WIPO Sequence 로 만든 .xml 을 고르세요(ST.25 .app 은 2022.7.1. 이전 출원용)',
      sequence_file_missing: '서열목록 파일이 없습니다 — 옮겼거나 지웠다면 「서열목록 넣기…」로 다시 고르세요',
      sequence_path_cp949: '파일 경로에 통특기 문자 집합(CP949)에 없는 글자가 있습니다 — 폴더 · 파일 이름을 바꾼 뒤 고르세요',
      'save_verify:bytes': '저장한 파일을 다시 읽어 보니 쓴 것과 다릅니다(동기화 폴더 · 백신이 바꿨을 수 있습니다). 고친 것은 그대로 있으니 다른 자리에 다시 저장하세요 — 덮인 판은 「이전 판」에 있습니다',
      'save_verify:structure': '저장한 파일이 검증을 통과하지 못했습니다. 고친 것은 그대로 있으니 다시 저장하세요 — 덮인 판은 「이전 판」에 있습니다',
      'save_verify:read': '저장한 파일을 다시 읽지 못했습니다. 고친 것은 그대로 있으니 다시 저장하세요 — 덮인 판은 「이전 판」에 있습니다',
      'save_verify:text': '저장한 파일의 글이 화면과 다릅니다. 고친 것은 그대로 있으니 다시 저장하세요 — 덮인 판은 「이전 판」에 있습니다',
      table_without_table: '【표】 표제 아래에 표가 없어 그 내용이 제출파일에서 빠집니다 — 표를 넣거나 표제를 지우세요(그림으로 넣은 표는 통특기에서 마무리하세요)',
      opinion_image: '의견서의 그림은 제출파일에 실을 수 없습니다 — 그림을 빼거나 통특기에서 제출파일을 만드세요',
      opinion_table: '의견서의 표는 제출파일에 실을 수 없습니다 — 표를 글로 풀어 쓰거나 통특기에서 제출파일을 만드세요',
      amendment_not_included: '바뀐 것이 보정서에 담기지 않는 항목뿐이라 보정서를 만들지 않았습니다 — 통특기에서 보정하세요',
      amendment_unread: '서안이 이 최종본의 이 자리를 그대로 읽지 못했습니다 — 이대로 만들면 고치지 않은 곳까지 보정서에 들어가니 통특기에서 보정서를 만드세요',
      amendment_repeated_number: '같은 번호의 항목이 둘이라 하나가 보정서에서 빠집니다 — 겹친 청구항 · 도면 번호를 고치고, 새로 넣은 표 · 수식이면 통특기에서 보정서를 만드세요',
      new_paragraph_alone: '새로 쓴 줄을 이어 붙일 번호 문단이 이 항목에 없어 보정서에 실을 수 없습니다 — 이미 있는 문단에 이어 쓰거나 통특기에서 보정서를 만드세요',
      new_paragraph_before_table: '표 바로 위에 새로 쓴 줄은 이어 붙일 번호 문단이 없어 보정서에 실을 수 없습니다 — 이미 있는 문단에 이어 쓰거나 통특기에서 보정서를 만드세요',
      table_in_section: '이 항목에는 표를 실을 수 없습니다 — 표를 글로 풀어 쓰거나 본문의 【표】로 옮기세요',
    };
    // 어디를 고칠지 아는 오류는 그 자리(표제 · 번호)를 앞에 붙인다.
    if (reason && plain[reason]) return value.details?.where ? `${value.details.where} — ${plain[reason]}` : plain[reason];
    if (value.code === 'cp949_invalid' && value.details?.char) {
      const code = value.details.char;
      const ch = String.fromCodePoint(parseInt(code.slice(2), 16));
      return `「${ch}」(${code})는 통특기 문자 집합(KS X 1001 · CP949)에 없는 글자라 넣을 수 없습니다`;
    }
    return `${value.code ?? ''} · ${value.phase ?? ''}${reason ? ` · ${reason}` : ''}`;
  }
  return String(error);
}
