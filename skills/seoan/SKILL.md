---
name: seoan
description: >
  서안(Seoan) 명령줄 hlt-cli 로 KIPO 전자출원 문서를 만들고 바꾸고 고친다 — .HLT 명세서 · 의견서 · 보정서 ·
  제출파일(.hlz/.fin). Use when the user wants to read or edit an .HLT, save an .HLT as Word (.docx),
  build an .HLT from Word/KIPO XML, start a blank 명세서 (특허 · 실용신안 · PCT) or a new 의견서, make a 보정서 from a 최종본 .fin,
  print an .HLT to PDF, or export/validate KIPO submission XML — from an agent harness or any shell.
---

# seoan — 하네스용 서안 API

모든 명령은 `hlt-cli <명령> …` 이고 stdout 에 **JSON 한 줄**(봉투)을 낸다.
판정은 봉투로만 한다: `ok: true` 면 성공 · 아니면 `error.code`(`output_exists` · `revision_conflict` …).
인자가 틀리면 `error.phase` 가 `usage` 이고 `error.details.usage` 에 그 명령의 사용법이 온다. 명령 이름이 틀리면 `details.did_you_mean` 이 가까운 명령을 알려 준다.
명령 목록 = `hlt-cli help` · 한 명령의 사용법과 요청(`--operations`) JSON 스키마 = `hlt-cli help <명령>`.
종료 코드 0 = 성공 · 2 = 실패 · 64 = 인자 잘못.

**규칙**
- 출력은 늘 **없는 새 파일**이다. 있으면 `output_exists` 로 거부한다 — 원본은 절대 덮이지 않는다. 다시 할 땐 새 이름으로.
  예외: `export-fin` · `export-amendment` 는 `--overwrite` 를 주면 있는 `.fin` · `.dta` 를 덮는다(사용자가 덮으라고 했을 때만 · 임시 파일에 다 쓴 뒤 바꿔 끼운다).
- 다루는 것은 **미공개 출원**이다. 파일 · 본문을 외부 서비스에 올리지 마라.
- 고친 `.HLT` 는 `hlt-cli verify <file>` 로 확인한다(`ok: true`).
- 실행한 명령은 한 줄씩 감사 로그에 남는다(인자 · 결과 · 걸린 시간 — 본문 없음). 맥은 `~/Library/Logs/io.github.tornado1014.seoan/cli-audit.jsonl` · `SEOAN_AUDIT_LOG=<경로>` 로 옮기고 `off` 로 끈다.

## 설치

```bash
command -v hlt-cli || cargo install --path <seoan-editor 저장소>/crates/hlt-cli
```

## 레시피

### 1. 읽기
```bash
hlt-cli inspect doc.HLT --kind paragraphs [--limit 500 --cursor <next_cursor>]   # id = "paragraph:N", text
hlt-cli inspect-docx in.docx · inspect-kipo-xml in.xml · inspect-hml in.hml
hlt-cli verify doc.HLT
```

### 2. Word 로 저장
```bash
hlt-cli export-docx doc.HLT doc.docx
```
표제(【발명의 설명】 · 【청구항 1】 …)는 나오고 식별번호(【0001】)는 안 나온다. 표(병합 칸) · 그림 · 굵게/첨자 유지 · 줄 간격 배수 2.8.

### 3. Word · KIPO XML → .HLT 명세서
```bash
hlt-cli generate-hlt spec.docx spec.HLT --dialect pct-patent            # PCT 국내진입
hlt-cli generate-hlt spec.docx spec.HLT --dialect patent-specification-ko # 국내출원
```
HLT 는 CP949 로 저장한다. CP949 밖 글자(`−` `é` NBSP …)는 대응표로 바뀌고 결과의 `cp949_substitutions` 에 남는다.
대응표에 없는 글자(CP949 밖 첨자 `⁵` · 이모지)는 `cp949_invalid`(`details.chars` = 전부)로 멈춘다 — 사용자에게 보여 주고
고른 대응을 `--substitutions map.json`(`{"⁵": "^5"}` · 빈 글 = 지움)으로 다시 준다.

### 4. 글 고치기
1. `inspect --kind paragraphs` 로 고칠 문단 id 를 찾는다.
2. `edits.json` = `[{"paragraph_id": "paragraph:3", "replacement": "새 글"}]`
3. 해시 · 판(revision)은 손으로 쓰지 말고 도우미로 채운다:
   ```bash
   python3 <이 스킬>/ops.py doc.HLT edits.json > ops.json
   hlt-cli edit-plan-variable doc.HLT --operations ops.json     # 미리 보기: decisions[].status = ready
   hlt-cli save-variable-as-new doc.HLT doc-2.HLT --operations ops.json
   ```
   글 길이가 같으면 `edit-plan` / `save-as-new` 도 된다. `skipped` 의 `reason: source_mismatch` = 문단 글이 바뀌었다 → ops.py 를 다시 돌려라. `hidden_controls_unsupported` = 표 · 그림이 든 문단이라 글로 못 고친다(표 칸은 `table-plan`).
- 서식 · 표 · 문단모양: `format-plan`/`save-formats-as-new` · `table-plan`/`save-table-as-new` · `set-paragraph-shapes-as-new` (요청 형식 = `hlt-cli help <명령>` 의 `request_schema`)
- 식별번호 매기기: `hlt-cli number-paragraphs doc.HLT numbered.HLT`

### 5. 빈 명세서 · 의견서 새로 쓰기
빈 명세서(앱 「새 명세서…」와 같은 서식). 종류 기본값은 `patent`, 선택사항은 쓴 것만 켠다:
```bash
hlt-cli new-spec spec.HLT --kind patent --drawings          # patent | utility | pct · --deferred(청구범위 제출유예) · --industrial(산업상 이용가능성)
```
실용신안은 도면이 늘 있고 PCT 는 제출유예가 없다 — `result` 에 실제로 적용한 선택사항이 나온다.
표제 아래 빈 문단은 아직 4번(`edit-plan-variable`)으로 채울 수 없다(`plain_code_unavailable`) — 내용이 있는 명세서는 Word 로 써서 3번으로 만들고, 빈 서식은 앱에서 채운다.

새 의견서:
본문을 글 파일로 쓴다 — **줄 하나 = 문단 하나**, 빈 줄 = 빈 문단. 【의견내용】 표제는 자동으로 붙는다.
```bash
hlt-cli new-opinion opinion.HLT --body body.txt
hlt-cli export-fin opinion.HLT opinion.fin --hlz-name opinion.hlz --app-date 2026-10-19 --app-time 20261019120000
```

### 6. 보정서
```bash
hlt-cli open-package final.fin current.HLT        # 최종본(.fin) · 제출파일(.hlz) → .HLT
# 4번으로 current.HLT → amended.HLT
hlt-cli export-amendment final.fin amended.HLT amended.fin --dta-name amend.dta --date 2026-10-19   # 보정서가 붙은 새 .fin
hlt-cli export-amendment before.HLT amended.HLT amend.dta                                            # 보정서 .dta 만
```

### 7. 인쇄 · 제출 XML
```bash
hlt-cli print-pdf doc.HLT doc.pdf --font <바탕 .ttc/.ttf> [--font-index 1]
hlt-cli render doc.HLT shots --font <바탕 .ttc/.ttf> [--font-index 1] [--page 3] [--grid]   # 쪽마다 PNG(인쇄 PDF 와 같은 그림) — 고친 결과를 눈으로 본다
hlt-cli export-kipo-xml doc.HLT doc.xml
hlt-cli validate-kipo-xml doc.fin --schema-dir <Epasl/INCLUDE/Schema>
hlt-cli check-claims doc.HLT --checker-dir <청구항 점검기 폴더>
```

### 8. 번역 수 대조
```bash
hlt-cli check-numbers doc.HLT source.docx     # 원문 = .docx · .pdf · XLIFF(.xlf · .xliff · .txlf · .mxliff)
```
원문과 짝지은 문장(짝이 문단뿐이면 문단)마다 수를 견준다. `mismatches[]` 의 `only_in_target` = 번역문에만 있는 수 · `only_in_source` = 원문에만 있는 수.
- 대조한 범위는 `pairs` 다. 짝이 없는 문단은 보지 않는다 — `unpaired` 가 그 문단 id 다(`pairs` 가 0 이면 본 것이 없다 · `warnings`).
- 원문이 Word · PDF 면 어긋남은 문단 단위로 온다. 수가 어긋난 문단이 짝 없이 남을 수도 있으니 `unpaired` 는 눈으로 본다. XLIFF 는 문장 단위다.
- 두 자리 이상만 본다(「제1」 대 first). 단위는 견주지 않는다. 글로 쓴 수(「10만」 대 100,000)는 어긋난 것으로 나온다 — 사람이 가른다.

## 한계
- 그림 삽입은 아직 앱(서안 편집기)에서만 된다. 표 넣기 · 줄 · 칸 · 병합 · 분할은 `table-plan`/`save-table-as-new` 로 된다.
- 빈 문단(글자 0)에 글 넣기는 아직 앱에서만 된다(`new-spec` 서식의 표제 아래 빈 문단 포함).
- Word 내보내기는 줄 · 쪽을 Word 가 다시 흘린다(HLT 쪽과 같지 않다).
