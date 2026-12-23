//! 편집 화면 명령(P5). 문서 상태는 `hlt_core::EditorSession` 이 들고, 여기는 대화상자와 직렬화만 한다.
//! 쪽은 화면에 보일 때 한 쪽씩 보낸다(1,288쪽 = 글자 80만 개를 한 번에 넘기지 않는다).

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use base64::Engine;
use hlt_core::{
    CharacterFormat, CoreError, EditorParagraph, EditorSession, ErrorCode, FigureKind, PlannedPage,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, Window, ipc::Response};
use tauri_plugin_dialog::DialogExt;

/// 창(탭) 하나의 문서.
#[derive(Default)]
pub struct Slot {
    pub session: Option<EditorSession>,
    /// 연 원본 파일(제출파일 기본 이름 · 폴더). `set_source` 로만 바꾼다.
    source: Option<PathBuf>,
    /// `source` 를 열거나 저장한 때의 표지 — 저장 전에 다른 곳에서 바뀌었는지 견준다.
    pub stamp: Option<Stamp>,
    /// 원문 창이 든 원문(문서가 바뀌거나 닫히면 비운다 — `swap_session`).
    pub held: Option<crate::source_pane::SourceState>,
    face: Arc<Mutex<Face>>,
}

/// 창의 겉: 문서가 있는가 · 어느 파일인가. 문서 잠금(`Slot`)과 따로 둔다 — 큰 문서를 굽거나 견주는 동안 그 문서는 오래
/// 잠겨 있는데, 창 닫기 · 끝내기 · Finder 파일을 받는 메인 스레드가 그것을 기다리면 모든 창이 멈춘다.
/// 문서 · 파일을 바꾸는 `swap_session` · `set_source` 만 고친다(고친 것이 있는가는 늘 문서에 묻는다).
#[derive(Clone, Default)]
struct Face {
    has_document: bool,
    source: Option<PathBuf>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

impl Slot {
    /// 문서를 바꿔 끼운다(`None` = 닫기). 이 문서에 맞춰 둔 원문은 같이 비운다.
    pub fn swap_session(&mut self, session: Option<EditorSession>) {
        self.session = session;
        self.held = None;
        locked(&self.face).has_document = self.session.is_some();
    }

    pub fn source(&self) -> Option<&std::path::Path> {
        self.source.as_deref()
    }

    /// 이 문서의 파일을 바꾼다. 돌려주는 것 = 전의 파일.
    pub fn set_source(&mut self, source: Option<PathBuf>) -> Option<PathBuf> {
        locked(&self.face).source = source.clone();
        std::mem::replace(&mut self.source, source)
    }
}

/// 창 하나: 문서 · 그 겉.
struct Tab {
    slot: Arc<Mutex<Slot>>,
    face: Arc<Mutex<Face>>,
}

impl Default for Tab {
    fn default() -> Self {
        let slot = Slot::default();
        Self {
            face: slot.face.clone(),
            slot: Arc::new(Mutex::new(slot)),
        }
    }
}

/// 파일 표지: 수정 시각 · 크기.
pub type Stamp = (std::time::SystemTime, u64);

pub fn stamp_of(path: &std::path::Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// 적어 둔 표지와 지금 파일이 다른가. 적어 둔 것이 없거나 파일이 없으면 묻지 않는다(없는 파일은 덮어도 잃을 것이 없다).
pub fn changed_since(stamp: Option<Stamp>, path: &std::path::Path) -> bool {
    match (stamp, stamp_of(path)) {
        (Some(before), Some(now)) => before != now,
        _ => false,
    }
}

/// 같은 파일인가 — 유닉스는 장치 · 아이노드(대소문자 · NFD/NFC · 심링크가 달라도), 그 밖은 정규 경로를 소문자로.
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(a), std::fs::metadata(b)) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
        _ => a == b,
    }
}

/// 여는 방식(창에 맡겨 두면 `open_path` 가 가져간다).
#[derive(Clone, Debug)]
pub enum OpenMode {
    /// 원본 보호: 화면이 고침을 막고 ⌘S 를 거절한다.
    ReadOnly,
    /// 이전 판 · 사본: 이름 없는 문서로(저장하면 이름을 묻는다) · 탭 제목.
    Copy(String),
}

/// 창(탭)마다 문서 하나. 문서마다 따로 잠근다 — 큰 문서를 다시 굽는 동안 다른 탭이 멈추지 않게.
#[derive(Default)]
pub struct EditorState {
    windows: Mutex<HashMap<String, Tab>>,
    /// 창 이름 → 열 파일(Finder 더블클릭 · 다른 탭에서 연 파일) — 그 창 화면이 준비되면 `editor_open_pending` 으로 가져간다.
    pending: Mutex<HashMap<String, PathBuf>>,
    /// 창 이름 → 지금 읽고 있는 파일(큰 문서는 수십 초 · 「열까요?」 물음 동안도). 다 읽을 때까지 그 창은 찬 창이다 —
    /// 비었다고 보면 그 사이 연 다른 문서(와 그 고침)를 늦게 끝난 문서가 말없이 밀어낸다.
    opening: Mutex<HashMap<String, PathBuf>>,
    tabs: AtomicUsize,
    /// 앱을 끝내는 중(⌘Q) — 탭을 하나씩 닫으며 저장을 묻고, 다 닫히면 끝낸다. 취소하면 멈춘다.
    pub quitting: std::sync::atomic::AtomicBool,
    /// 앱이 다 떴다(그 전에 온 Finder 파일은 첫 창 몫).
    pub ready: std::sync::atomic::AtomicBool,
    /// 창 → 확인 표를 기다리는 불러오기(CP949 밖 글자를 고른 뒤 `editor_import_finish` 가 굽는다).
    pending_import: Mutex<HashMap<String, PendingImport>>,
    /// 불러와 만든 HLT → 원고에서 옮기지 못한 것. 그 파일을 연 탭(새 탭일 수도 있다)이 한 번 가져가 보인다(`editor_import_notes`).
    import_notes: Mutex<HashMap<PathBuf, Vec<hlt_core::ImportNote>>>,
    /// 일괄 처리 「멈춤」(다음 파일부터 멈춘다).
    batch_stop: std::sync::atomic::AtomicBool,
    /// 창 → 여는 방식(읽기 전용 · 이전 판).
    modes: Mutex<HashMap<String, OpenMode>>,
}

/// 「여는 중」 표 — 어떻게 끝나든(열림 · 취소 · 오류) 떨어지면서 지운다.
struct Opening<'a> {
    state: &'a EditorState,
    label: String,
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        locked(&self.state.opening).remove(&self.label);
    }
}

/// 불러온 원본(CP949 바꾸기 전) · 굽을 자리.
struct PendingImport {
    document: hlt_core::HmlDocument,
    payloads: Vec<hlt_core::GeneratedImagePayload>,
    input: PathBuf,
    output: PathBuf,
    dialect: hlt_core::GenerationDialect,
    notes: Vec<hlt_core::ImportNote>,
}

/// 불러오기 결과: 연 화면, 또는 CP949 밖 글자 확인 표(이때 `editor_import_finish` 로 잇는다).
#[derive(Serialize)]
pub struct ImportDto {
    pub view: Option<EditorViewDto>,
    pub review: Vec<hlt_core::Cp949Finding>,
}

impl ImportDto {
    fn cancelled() -> Self {
        Self {
            view: None,
            review: Vec::new(),
        }
    }
}

impl EditorState {
    pub(crate) fn slot(&self, label: &str) -> Arc<Mutex<Slot>> {
        locked(&self.windows)
            .entry(label.to_string())
            .or_default()
            .slot
            .clone()
    }

    /// 창마다의 겉(탭 차례) — 문서 잠금을 기다리지 않는다.
    fn faces(&self) -> Vec<(String, Face)> {
        let mut faces: Vec<(String, Face)> = locked(&self.windows)
            .iter()
            .map(|(label, tab)| (label.clone(), locked(&tab.face).clone()))
            .collect();
        faces.sort_by_key(|(label, _)| crate::recent::tab_order(label));
        faces
    }

    /// 문서가 열려 있거나 · 열 파일을 맡겼거나 · 여는 중인가(열기 · Finder 파일을 이 창에 둘지 새 탭에 둘지).
    /// ⛔ 이 차례로 본다(맡김 → 여는 중 → 열림) — 거꾸로 보면 그 사이 다음 단계로 넘어간 파일을 놓친다.
    pub fn has_document(&self, label: &str) -> bool {
        let holds = |files: &Mutex<HashMap<String, PathBuf>>| locked(files).contains_key(label);
        holds(&self.pending) || holds(&self.opening) || self.has_session(label)
    }

    fn has_session(&self, label: &str) -> bool {
        self.faces()
            .iter()
            .any(|(each, face)| each == label && face.has_document)
    }

    /// 이 창에서 `path` 를 열기 시작한다. 빈 창이 아니면 `None` — 새 탭에서 연다.
    fn begin(&self, label: &str, path: &std::path::Path) -> Option<Opening<'_>> {
        let mut opening = locked(&self.opening);
        if opening.contains_key(label)
            || locked(&self.pending).contains_key(label)
            || self.has_session(label)
        {
            return None;
        }
        opening.insert(label.to_string(), path.to_path_buf());
        Some(Opening {
            state: self,
            label: label.to_string(),
        })
    }

    /// 이 창에 맡긴 파일을 꺼내 열기 시작한다(맡김 → 여는 중을 한 번에 — 그 사이 빈 창으로 보이지 않게).
    /// 맡긴 뒤 이 창에 다른 문서가 열렸거나 열리는 중이면 표는 `None` — 밀어내지 않고 새 탭에서 연다.
    fn begin_pending(&self, label: &str) -> Option<(PathBuf, Option<Opening<'_>>)> {
        let mut opening = locked(&self.opening);
        let path = locked(&self.pending).remove(label)?;
        if opening.contains_key(label) || self.has_session(label) {
            return Some((path, None));
        }
        opening.insert(label.to_string(), path.clone());
        Some((
            path,
            Some(Opening {
                state: self,
                label: label.to_string(),
            }),
        ))
    }

    /// 문서가 열린 창들(닫을 때 저장을 물을 차례).
    pub fn open_windows(&self) -> Vec<String> {
        self.faces()
            .into_iter()
            .filter(|(_, face)| face.has_document)
            .map(|(label, _)| label)
            .collect()
    }

    /// 열린 탭의 파일(탭 차례) — 다음 실행 때 되살린다.
    pub fn open_sources(&self) -> Vec<PathBuf> {
        self.faces()
            .into_iter()
            .filter(|(_, face)| face.has_document)
            .filter_map(|(_, face)| face.source)
            .collect()
    }

    /// 고친 것이 있는가. 일하다 죽은 스레드가 잠금을 망가뜨린 문서도 그대로 본다 — 「없다」고 하면 묻지 않고 닫히며
    /// 고친 글과 복구본이 함께 사라진다.
    fn is_dirty(&self, label: &str) -> bool {
        let slot = self.slot(label);
        let slot = locked(&slot);
        slot.session.as_ref().is_some_and(EditorSession::is_dirty)
    }

    /// 그 파일을 든 창(열려고 맡긴 파일 · 여는 중인 파일 · 열린 문서). 다른 일로 바쁜 탭(긴 다시 굽기)도 찾는다.
    pub fn window_of(&self, path: &std::path::Path) -> Option<String> {
        let within = |files: &Mutex<HashMap<String, PathBuf>>| {
            // 파일을 견주는 동안(네트워크 드라이브면 느리다) 잠금을 쥐지 않는다.
            let files = locked(files).clone();
            files
                .into_iter()
                .find(|(_, file)| same_file(file, path))
                .map(|(label, _)| label)
        };
        within(&self.pending)
            .or_else(|| within(&self.opening))
            .or_else(|| {
                self.faces()
                    .into_iter()
                    .find(|(_, face)| {
                        face.source
                            .as_deref()
                            .is_some_and(|source| same_file(source, path))
                    })
                    .map(|(label, _)| label)
            })
    }

    fn set_mode(&self, label: &str, mode: OpenMode) {
        if let Ok(mut modes) = self.modes.lock() {
            modes.insert(label.to_string(), mode);
        }
    }

    fn take_mode(&self, label: &str) -> Option<OpenMode> {
        locked(&self.modes).remove(label)
    }

    fn keep_import_notes(&self, output: &std::path::Path, notes: Vec<hlt_core::ImportNote>) {
        // 비었어도 적는다 — 같은 자리에 다시 불러온 것이면 앞 알림이 남지 않게.
        locked(&self.import_notes).insert(output.to_path_buf(), notes);
    }

    fn take_import_notes(&self, output: &std::path::Path) -> Vec<hlt_core::ImportNote> {
        locked(&self.import_notes)
            .remove(output)
            .unwrap_or_default()
    }

    pub fn set_pending(&self, label: &str, path: PathBuf) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(label.to_string(), path);
        }
    }

    /// 창을 닫으면 그 문서를 놓는다.
    pub fn forget(&self, label: &str) {
        if let Ok(mut windows) = self.windows.lock() {
            windows.remove(label);
        }
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(label);
        }
        locked(&self.opening).remove(label);
        self.take_mode(label);
    }
}

/// 이미 다른 탭에 열린 파일이면 그 탭을 앞으로 가져온다(같은 파일을 두 탭에서 고치면 나중 저장이 앞 저장을 덮는다).
/// 옮겼으면 `true`.
pub fn focus_if_open(app: &AppHandle, path: &std::path::Path) -> bool {
    use tauri::Emitter;
    let Some(label) = app.state::<EditorState>().window_of(path) else {
        return false;
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit_to(
        label.as_str(),
        "notice",
        "이미 이 탭에 열려 있는 파일입니다 — 같은 파일을 두 탭에서 고치지 않게 이 탭으로 옮겼습니다.",
    );
    true
}

/// 사유가 붙은 거절(화면이 사유로 알린다).
fn refused(reason: &str) -> CoreError {
    let mut error = CoreError::new(ErrorCode::PathNotAllowed, "editor", false);
    error.details.insert("reason".into(), reason.into());
    error
}

/// 다른 탭에 열린 파일에는 쓰지 않는다(그 탭의 문서와 디스크 파일이 어긋난다).
fn refuse_if_open_elsewhere(
    state: &State<'_, EditorState>,
    window: &Window,
    path: &std::path::Path,
) -> Result<(), CoreError> {
    match state.window_of(path) {
        Some(label) if label != window.label() => Err(refused("open_elsewhere")),
        _ => Ok(()),
    }
}

/// 있는 파일을 덮기 직전에 그 파일을 이전 판으로 남긴다. 못 남겨도 저장은 잇는다(알린다).
fn keep_history(app: &AppHandle, path: &std::path::Path) {
    let settings = crate::settings::read(app);
    let kept = crate::history::root(app).map(|root| {
        crate::history::prune_older_than(
            &root,
            settings.history_days,
            chrono::Local::now().naive_local(),
        );
        crate::history::keep(
            &root,
            path,
            settings.history_keep,
            &crate::history::stamp_now(),
        )
    });
    if !matches!(kept, Some(Ok(()))) {
        app.dialog()
            .message(format!(
                "「{}」의 이전 판을 남기지 못했습니다. 저장은 그대로 합니다.",
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
            .title("서안 통특기")
            .show(|_| {});
    }
}

/// 새 탭(macOS 창 탭 — 같은 `tabbing_identifier` 창에 붙인다). 파일을 주면 그 탭 화면이 뜨자마자 연다.
pub fn new_tab(
    app: &AppHandle,
    parent: Option<&str>,
    path: Option<PathBuf>,
) -> Result<(), CoreError> {
    new_tab_with(app, parent, path, None)
}

fn new_tab_with(
    app: &AppHandle,
    parent: Option<&str>,
    path: Option<PathBuf>,
    mode: Option<OpenMode>,
) -> Result<(), CoreError> {
    let state = app.state::<EditorState>();
    let label = format!("doc-{}", state.tabs.fetch_add(1, Ordering::SeqCst) + 1);
    if let Some(path) = path {
        state.set_pending(&label, path);
    }
    if let Some(mode) = mode {
        state.set_mode(&label, mode);
    }
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("서안 통특기")
        .inner_size(1120.0, 780.0)
        .min_inner_size(720.0, 620.0);
    // 창 탭 묶기는 macOS 만 있다(윈도는 창마다 따로 뜬다).
    #[cfg(target_os = "macos")]
    let builder = builder.tabbing_identifier("seoan");
    let window = builder.build().map_err(|_| {
        // 없는 창이 파일을 쥐고 있으면 그 파일은 다시 켤 때까지 「이미 열려 있다」며 안 열린다.
        state.forget(&label);
        CoreError::new(ErrorCode::IoError, "new_tab", false)
    })?;
    #[cfg(target_os = "macos")]
    if let Some(parent) = parent.and_then(|label| app.get_webview_window(label)) {
        attach_tab(&parent, &window);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (parent, window);
    Ok(())
}

/// 새 창을 부모 창의 탭으로 붙인다(AppKit `addTabbedWindow:ordered:` · 메인 스레드에서).
#[cfg(target_os = "macos")]
fn attach_tab(parent: &tauri::WebviewWindow, child: &tauri::WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
    let (Ok(parent_window), Ok(child_window)) = (parent.ns_window(), child.ns_window()) else {
        return;
    };
    // 창 포인터는 Send 가 아니라 주소로 넘긴다 — 두 창은 방금 만들었고 메인 스레드에서만 만진다.
    let (parent_window, child_window) = (parent_window as usize, child_window as usize);
    let _ = parent.run_on_main_thread(move || unsafe {
        let parent = &*(parent_window as *const NSWindow);
        let child = &*(child_window as *const NSWindow);
        parent.addTabbedWindow_ordered(child, NSWindowOrderingMode::Above);
    });
}

#[derive(Serialize)]
pub struct EditorViewDto {
    pub title: String,
    pub editable: bool,
    /// 읽기 전용으로 열었다(`editable` 도 거짓) — 화면이 「보기 전용」과 다른 까닭을 알린다.
    pub read_only: bool,
    pub page_count: usize,
    pub page_width: f64,
    pub page_height: f64,
    pub paragraphs: Vec<EditorParagraph>,
    /// 문단 → 처음 나오는 쪽(0 기준). 구조 창에서 그 쪽으로 간다.
    pub paragraph_pages: std::collections::BTreeMap<String, usize>,
    /// 편집 모델을 뒤에서 만드는 중(첫 고침이 그만큼 기다린다).
    pub preparing: bool,
    /// 표 칸 글(칸 id → 글 · 그림 `_`) — 쪽 위 칸 편집. 모델이 아직 없으면 비고 화면이 칸마다 묻는다.
    pub cells: std::collections::BTreeMap<String, String>,
    /// 방금 고침에서 CP949 에 없어 바꾼 글자들(한 번만 실린다 — 화면이 알린다).
    pub cp949_substitutions: Vec<hlt_core::Cp949Substitution>,
    /// 판 번호(고침 · 되돌리기마다 늘어난다) — 상시 점검 결과가 낡았는지 가린다.
    pub revision: u64,
    /// 상시 점검 대상인가(의견서는 아니다).
    pub live_checks: bool,
}

fn view(session: &mut EditorSession, title: String) -> EditorViewDto {
    session.poll();
    EditorViewDto {
        preparing: session.preparing(),
        title,
        editable: session.editable() && !session.read_only,
        read_only: session.read_only,
        revision: session.revision(),
        live_checks: session.document.summary.document_type_raw & 0x7fff != 7,
        page_count: session.plan.pages.len(),
        page_width: session.plan.width,
        page_height: session.plan.height,
        paragraphs: session.paragraphs(),
        cells: session.cell_texts(),
        cp949_substitutions: std::mem::take(&mut session.cp949_substitutions),
        paragraph_pages: session
            .plan
            .pages
            .iter()
            .enumerate()
            .rev()
            .flat_map(|(index, page)| {
                page.lines
                    .iter()
                    .filter_map(move |line| line.paragraph.clone().map(|id| (id, index)))
            })
            .collect(),
    }
}

fn title(session: &EditorSession) -> String {
    session.document.summary.document_tree_label.clone()
}

/// 이 창(탭)의 문서로 일한다.
fn with_session<T>(
    state: &State<'_, EditorState>,
    window: &Window,
    run: impl FnOnce(&mut EditorSession) -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let slot = state.slot(window.label());
    let mut guard = slot
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "editor_lock", false))?;
    let session = guard
        .session
        .as_mut()
        .ok_or_else(|| CoreError::new(ErrorCode::PathNotAllowed, "editor_closed", false))?;
    run(session)
}

/// 이 탭에 지금 열린 문서의 표 — 연 문서마다 다르고 고쳐도 그대로다.
fn document_id(state: &State<'_, EditorState>, window: &Window) -> Option<u64> {
    let slot = state.slot(window.label());
    let slot = locked(&slot);
    slot.session
        .as_ref()
        .map(|session| session.revision() >> 32)
}

/// 저장 자리를 묻기 전의 그 문서인가. 저장 창이 떠 있어도 이 탭은 쓸 수 있어(윈도의 저장 창은 창을 막지 않는다 · 뒤에 가려지기도
/// 한다) 그 사이 다른 문서를 열 수 있다 — 그대로 쓰면 그 문서가 앞 문서의 이름 · 파일을 덮는다.
fn still_open(session: &EditorSession, asked: Option<u64>) -> Result<(), CoreError> {
    if asked == Some(session.revision() >> 32) {
        Ok(())
    } else {
        Err(refused("document_changed"))
    }
}

/// 파일 고르기 · 저장 창. 이 창에 매어 띄운다 — 매지 않으면 윈도에서 편집 창 뒤로 숨고, 떠 있는 동안에도 문서를 고칠 수 있다.
pub(crate) fn file_dialog(
    app: &AppHandle,
    window: &Window,
) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file();
    #[cfg(any(windows, target_os = "macos"))]
    let dialog = dialog.set_parent(window);
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = window;
    dialog
}

#[tauri::command]
pub async fn editor_open(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let Some(picked) = file_dialog(&app, &window)
        .add_filter("명세서 · 제출파일", &["HLT", "hlt", "fin", "hlz"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|_| CoreError::new(ErrorCode::PathNotAllowed, "select", false))?;
    open_picked(&app, &state, &window, path).await
}

/// 놓은 파일 열기: 고르기 창만 건너뛰고 `editor_open` 과 같은 몸통(이미 연 파일이면 그 탭 · 문서가 있으면 새 탭).
#[tauri::command]
pub async fn editor_open_dropped(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    path: String,
) -> Result<Option<EditorViewDto>, CoreError> {
    let path = dropped(path, &["hlt", "fin", "hlz"])?;
    open_picked(&app, &state, &window, path).await
}

async fn open_picked(
    app: &AppHandle,
    state: &State<'_, EditorState>,
    window: &Window,
    path: PathBuf,
) -> Result<Option<EditorViewDto>, CoreError> {
    if focus_if_open(app, &path) {
        return Ok(None);
    }
    open_here(app, state, window, path, None).await
}

/// 읽기 전용으로 열기(원본 보호): 고칠 수 없고 ⌘S 를 거절한다 — 사본은 「다른 이름으로 저장」.
#[tauri::command]
pub async fn editor_open_read_only(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let Some(path) = file_dialog(&app, &window)
        .add_filter("명세서 · 제출파일", &["HLT", "hlt", "fin", "hlz"])
        .blocking_pick_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    if focus_if_open(&app, &path) {
        return Ok(None);
    }
    open_here(&app, &state, &window, path, Some(OpenMode::ReadOnly)).await
}

/// 이 탭에 문서가 있으면 새 탭에서(`None` = 이 탭은 그대로), 없으면 여기서 연다.
async fn open_here(
    app: &AppHandle,
    state: &State<'_, EditorState>,
    window: &Window,
    path: PathBuf,
    mode: Option<OpenMode>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let Some(opening) = state.begin(window.label(), &path) else {
        new_tab_with(app, Some(window.label()), Some(path), mode)?;
        return Ok(None);
    };
    open_path(state, window, path, mode, Some(opening)).await
}

/// 지금 문서의 이전 판(새것부터 · 저장할 때 덮인 판).
#[tauri::command]
pub async fn editor_history_list(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Vec<crate::history::Kept>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    Ok(match (crate::history::root(&app), source) {
        (Some(root), Some(source)) => crate::history::list(&root, &source),
        _ => Vec::new(),
    })
}

/// 이전 판 하나(목록 차례)를 새 탭에 이름 없는 문서로 연다 — 원본에 덮지 않는다(저장하면 이름을 묻는다).
/// 경로는 화면에서 받지 않는다(목록을 다시 만들어 차례로 고른다).
#[tauri::command]
pub async fn editor_history_open(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    index: usize,
) -> Result<Option<EditorViewDto>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone())
        .ok_or_else(|| refused("history_none"))?;
    let root = crate::history::root(&app).ok_or_else(|| refused("history_none"))?;
    let kept = crate::history::list(&root, &source)
        .into_iter()
        .nth(index)
        .ok_or_else(|| refused("history_none"))?;
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = format!("이전 판: {name} ({})", kept.saved);
    open_here(
        &app,
        &state,
        &window,
        kept.path,
        Some(OpenMode::Copy(title)),
    )
    .await
}

/// 불러와 HLT 만들기: 워드 · KIPO XML · HML → 새 `.HLT`(CLI `generate-hlt` 와 같은 길) → 연다.
/// 출원 종류(PCT · 국내)는 묻는다 — 생성 규칙(섹션 표제 · 줄지도)이 갈리는데 파일만 보고는 못 가른다.
#[tauri::command]
pub async fn editor_import(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<ImportDto, CoreError> {
    let Some(input) = file_dialog(&app, &window)
        .add_filter(
            "워드 · 한글 · KIPO XML · HML",
            &["docx", "hwp", "hwpx", "xml", "hml"],
        )
        .blocking_pick_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(ImportDto::cancelled());
    };
    import_picked(&window, &app, &state, input).await
}

/// 놓은 파일 불러오기: 고르기 창만 건너뛰고 `editor_import` 와 같은 몸통(출원 종류 · 저장 위치 · 확인 표).
#[tauri::command]
pub async fn editor_import_dropped(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    path: String,
) -> Result<ImportDto, CoreError> {
    let path = dropped(path, &["docx", "hwp", "hwpx", "xml", "hml"])?;
    import_picked(&window, &app, &state, path).await
}

async fn import_picked(
    window: &Window,
    app: &AppHandle,
    state: &State<'_, EditorState>,
    input: PathBuf,
) -> Result<ImportDto, CoreError> {
    let Some(dialect) = ask_dialect(app, window, "불러와 HLT 만들기") else {
        return Ok(ImportDto::cancelled());
    };
    let mut dialog = file_dialog(&app, &window)
        .set_file_name(format!("{}.HLT", stem(&input.to_string_lossy())))
        .add_filter("HLT", &["HLT"]);
    if let Some(folder) = input.parent() {
        dialog = dialog.set_directory(folder);
    }
    let Some(output) = dialog
        .blocking_save_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(ImportDto::cancelled());
    };
    refuse_if_open_elsewhere(state, window, &output)?;
    let source = input.clone();
    let (document, payloads, notes, review) = tauri::async_runtime::spawn_blocking(move || {
        let (document, payloads, notes) = hlt_core::load_generation_source_with_notes(&source)?;
        let review = hlt_core::scan_cp949(&document);
        Ok::<_, CoreError>((document, payloads, notes, review))
    })
    .await
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))??;
    let pending = PendingImport {
        document,
        payloads,
        input,
        output,
        dialect,
        notes,
    };
    // CP949 밖 글자가 있으면 확인 표부터(화면이 고른 뒤 `editor_import_finish`).
    if !review.is_empty() {
        state
            .pending_import
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "import_lock", false))?
            .insert(window.label().to_string(), pending);
        return Ok(ImportDto { view: None, review });
    }
    let view = bake_import(window, app, state, pending, hlt_core::Cp949Choices::new()).await?;
    Ok(ImportDto {
        view,
        ..ImportDto::cancelled()
    })
}

/// 화면이 넘긴 놓은 파일 경로 — 고르기 창의 확장자 필터와 같은 것만 받는다.
fn dropped(path: String, extensions: &[&str]) -> Result<PathBuf, CoreError> {
    let path = PathBuf::from(path);
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if extensions.contains(&ext.as_str()) {
        Ok(path)
    } else {
        Err(CoreError::new(ErrorCode::PathNotAllowed, "select", false))
    }
}

/// 지금 판 문단마다 원문 짝 이름(`p:0001` · `claim:3` · 없으면 `null`) — 화면 문단 차례 그대로.
#[tauri::command]
pub async fn editor_paragraph_keys(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<Option<String>>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(hlt_core::paragraph_keys(&session.paragraphs()))
    })
}

/// 번호 다시 매기기 미리 보기(계획 전체): 바꿀 문단에 더해 지운 항 · 도면을 가리키는 인용과 고치지 않은 번호.
#[tauri::command]
pub async fn editor_renumber_preview(
    window: Window,
    state: State<'_, EditorState>,
    figures: bool,
) -> Result<hlt_core::RenumberPlan, CoreError> {
    with_session(&state, &window, |session| {
        let paragraphs = session.paragraphs();
        if figures {
            hlt_core::figure_renumber(&paragraphs)
        } else {
            hlt_core::claim_renumber(&paragraphs)
        }
    })
}

/// 여러 문단 글을 한 번에(되돌리기 한 번) — 번호 다시 매기기 적용.
#[tauri::command]
pub async fn editor_replace_texts(
    window: Window,
    state: State<'_, EditorState>,
    edits: Vec<(String, String)>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.replace_texts(&edits)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 제출 전 점검 「한 칸으로 모두 고치기」.
#[tauri::command]
pub async fn editor_fix_double_spaces(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.fix_double_spaces()?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 표준서식으로 고침(본문 줄 간격 280% · 글자 12pt · 되돌리기 한 번). 고친 문단 수는 화면이 고친 뒤 점검으로 안다.
#[tauri::command]
pub async fn editor_standardize_format(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<StandardizedDto, CoreError> {
    with_session(&state, &window, |session| {
        let changed = session.standardize_format()?;
        let title = title(session);
        Ok(StandardizedDto {
            view: view(session, title),
            changed,
        })
    })
}

#[derive(serde::Serialize)]
pub struct StandardizedDto {
    view: EditorViewDto,
    changed: usize,
}

/// 그림 붙이기(클립보드 그림 · 통특기 매뉴얼 4.7.2): `monochrome` 이면 흑백 2색(「붙이기」), 아니면 원본 색(「이미지 붙이기 › Color」).
/// `offset` 이 있으면 `after` = 표 칸 id 의 그 자리.
#[tauri::command]
pub async fn editor_paste_picture(
    window: Window,
    state: State<'_, EditorState>,
    after: String,
    offset: Option<usize>,
    png_base64: String,
    monochrome: bool,
) -> Result<EditorViewDto, CoreError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png_base64)
        .map_err(|_| CoreError::new(ErrorCode::UnsupportedFormat, "picture", false))?;
    let bytes = if monochrome {
        hlt_core::monochrome_png(&bytes)?
    } else {
        bytes
    };
    with_session(&state, &window, |session| {
        match offset {
            Some(offset) => session.insert_picture_in_cell(&after, offset, &bytes)?,
            None => session.insert_picture(&after, &bytes)?,
        }
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 부호 목록(상세설명 「이름(부호)」 · 【부호의 설명】 — 부호 숫자 차례).
#[tauri::command]
pub async fn editor_sign_table(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<hlt_core::SignRow>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(hlt_core::sign_table(&session.paragraphs()))
    })
}

/// 일괄 처리 진행(창마다): 지금 파일 차례(0부터) · 전체 · 파일 이름.
#[derive(Clone, Serialize)]
struct BatchProgressDto {
    at: usize,
    total: usize,
    file: String,
}

/// 일괄 처리의 한 걸음: 진행을 그 창에 알리고, 「멈춤」을 눌렀으면 `false`.
fn batch_step(
    app: &AppHandle,
    label: &str,
) -> impl FnMut(usize, usize, &str) -> bool + Send + use<> {
    use tauri::Emitter;
    let app = app.clone();
    let label = label.to_string();
    move |at, total, file| {
        let _ = app.emit_to(
            &label,
            "batch-progress",
            BatchProgressDto {
                at,
                total,
                file: file.to_string(),
            },
        );
        !app.state::<EditorState>().batch_stop.load(Ordering::SeqCst)
    }
}

/// 일괄 HLT 만들기: 폴더를 고르고 출원 종류를 한 번 묻고, 폴더 안 워드 · XML · HML 을 하나씩 HLT 로(있으면 건너뜀). 취소 = `null`.
#[tauri::command]
pub async fn editor_batch_generate(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<Vec<hlt_core::BatchRow>>, CoreError> {
    let Some(folder) = file_dialog(&app, &window)
        .set_title("HLT 로 만들 워드 · XML · HML 이 든 폴더")
        .blocking_pick_folder()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    let Some(dialect) = ask_dialect(&app, &window, "폴더 HLT 만들기") else {
        return Ok(None);
    };
    state.batch_stop.store(false, Ordering::SeqCst);
    let step = batch_step(&app, window.label());
    tauri::async_runtime::spawn_blocking(move || {
        hlt_core::batch_generate_hlt(&folder, dialect, step)
    })
    .await
    .map(Some)
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))
}

/// 일괄 제출 전 점검: 폴더를 고르고 그 안 HLT · 최종본마다 점검(종류별 수). 취소 = `null`.
#[tauri::command]
pub async fn editor_batch_check(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<Vec<hlt_core::BatchCheckRow>>, CoreError> {
    let Some(folder) = file_dialog(&app, &window)
        .set_title("점검할 HLT · 최종본(.fin)이 든 폴더")
        .blocking_pick_folder()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    state.batch_stop.store(false, Ordering::SeqCst);
    let step = batch_step(&app, window.label());
    tauri::async_runtime::spawn_blocking(move || hlt_core::batch_submission_checks(&folder, step))
        .await
        .map(Some)
        .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))
}

/// 일괄 처리 멈춤(지금 파일을 끝내고 멈춘다).
#[tauri::command]
pub fn editor_batch_stop(state: State<'_, EditorState>) {
    state.batch_stop.store(true, Ordering::SeqCst);
}

/// 표를 CSV 로 저장(엑셀이 한글을 읽게 BOM 을 붙인다). 저장한 경로(취소 = `null`).
#[tauri::command]
pub async fn editor_save_csv(
    window: Window,
    app: AppHandle,
    name: String,
    text: String,
) -> Result<Option<String>, CoreError> {
    let Some(path) = pick_save(&app, &window, &name, "csv") else {
        return Ok(None);
    };
    write_replacing(&path, format!("\u{feff}{text}").as_bytes())
        .map_err(|_| CoreError::new(ErrorCode::IoError, "save_csv", false))?;
    Ok(Some(path.display().to_string()))
}

/// 출원 종류(PCT · 국내)를 묻는다 — 생성 규칙(섹션 표제 · 줄지도)이 갈리는데 파일만 보고는 못 가른다. 취소 = `None`.
fn ask_dialect(
    app: &AppHandle,
    window: &Window,
    title: &str,
) -> Option<hlt_core::GenerationDialect> {
    use hlt_core::GenerationDialect;
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogResult};
    match app
        .dialog()
        .message("어떤 출원으로 만들까요?")
        .title(title)
        .parent(&window)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            "PCT 국내진입".into(),
            "국내 출원".into(),
            "취소".into(),
        ))
        .blocking_show_with_result()
    {
        MessageDialogResult::Yes => Some(GenerationDialect::PctPatent),
        MessageDialogResult::Custom(label) if label == "PCT 국내진입" => {
            Some(GenerationDialect::PctPatent)
        }
        MessageDialogResult::No => Some(GenerationDialect::PatentSpecificationKo),
        MessageDialogResult::Custom(label) if label == "국내 출원" => {
            Some(GenerationDialect::PatentSpecificationKo)
        }
        _ => None,
    }
}

/// 확인 표 뒤: 고른 대응(글자 → 바꿀 글 · 빈 글 = 지움)으로 굽고 연다. `None` = 취소(불러오기를 버린다).
#[tauri::command]
pub async fn editor_import_finish(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    choices: Option<std::collections::BTreeMap<String, String>>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let pending = state
        .pending_import
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "import_lock", false))?
        .remove(window.label());
    let (Some(pending), Some(choices)) = (pending, choices) else {
        return Ok(None);
    };
    let choices = choices
        .into_iter()
        .filter_map(|(from, to)| from.chars().next().map(|ch| (ch, to)))
        .collect();
    bake_import(&window, &app, &state, pending, choices).await
}

/// CP949 밖 글자 찾기(편집기 붙여넣기 · 확인 표의 「직접 입력」 칸 검사).
#[tauri::command]
pub fn editor_cp949_scan(text: String) -> Vec<hlt_core::Cp949Finding> {
    hlt_core::scan_cp949_text(&text)
}

async fn bake_import(
    window: &Window,
    app: &AppHandle,
    state: &State<'_, EditorState>,
    pending: PendingImport,
    choices: hlt_core::Cp949Choices,
) -> Result<Option<EditorViewDto>, CoreError> {
    let output = pending.output.clone();
    let notes = pending.notes.clone();
    // 있던 문서 자리에 새로 굽는다 — 저장 대화상자의 「대치」를 잘못 눌러도 되찾을 수 있게 이전 판으로 남긴다.
    keep_history(app, &output);
    tauri::async_runtime::spawn_blocking(move || {
        let PendingImport {
            mut document,
            payloads,
            input,
            output,
            dialect,
            ..
        } = pending;
        hlt_core::apply_cp949(&mut document, &choices)?;
        bake_replacing(&output, |staged| {
            hlt_core::save_generated_hlt_as_new(
                &input,
                &document,
                dialect,
                &payloads,
                staged,
                hlt_core::WriteOptions::default(),
            )
            .map(|_| ())
        })
    })
    .await
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))??;
    state.keep_import_notes(&output, notes);
    open_here(app, state, window, output, None).await
}

/// 이 탭의 문서가 방금 불러와 만든 것이면 원고에서, 연 제출파일(.fin · .hlz)이면 거기서 옮기지 못한 것(각주 · 글상자 · 못 읽은
/// 번호 문단 …). 한 번만 준다.
#[tauri::command]
pub async fn editor_import_notes(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<hlt_core::ImportNote>, CoreError> {
    let slot = state.slot(window.label());
    let (source, opened) = {
        let mut slot = locked(&slot);
        let opened = slot
            .session
            .as_mut()
            .map(EditorSession::take_opened_notes)
            .unwrap_or_default();
        (slot.source.clone(), opened)
    };
    let mut notes = source
        .map(|path| state.take_import_notes(&path))
        .unwrap_or_default();
    notes.extend(opened);
    Ok(notes)
}

/// 새 의견서: 의견서 서식(빈 문서 + 【의견내용】)으로 새 `.HLT` 를 만들고 연다(이 탭에 문서가 있으면 새 탭).
/// `body` 가 있으면 그 글(줄 하나 = 본문 문단 하나)로 채운다 — 「보정 근거」 초안의 「새 의견서로 열기」.
#[tauri::command]
pub async fn editor_new_opinion(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    body: Option<String>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let Some(output) = pick_save(&app, &window, "의견서.HLT", "HLT") else {
        return Ok(None);
    };
    refuse_if_open_elsewhere(&state, &window, &output)?;
    keep_history(&app, &output);
    let target = output.clone();
    tauri::async_runtime::spawn_blocking(move || {
        bake_replacing(&target, |staged| match body {
            Some(body) => hlt_core::opinion_hlt_from_text(&body, staged),
            None => hlt_core::save_new_opinion_as_new(staged, hlt_core::WriteOptions::default())
                .map(|_| ()),
        })
    })
    .await
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))??;
    open_here(&app, &state, &window, output, None).await
}

/// 새 명세서(통특기 「국내출원 새문서」): 종류 + 선택사항으로 빈 명세서를 만들고 연다(이 탭에 문서가 있으면 새 탭).
#[tauri::command]
pub async fn editor_new_specification(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    kind: hlt_core::SpecKind,
    options: hlt_core::SpecOptions,
) -> Result<Option<EditorViewDto>, CoreError> {
    let Some(output) = pick_save(&app, &window, "명세서.HLT", "HLT") else {
        return Ok(None);
    };
    refuse_if_open_elsewhere(&state, &window, &output)?;
    keep_history(&app, &output);
    let target = output.clone();
    tauri::async_runtime::spawn_blocking(move || {
        bake_replacing(&target, |staged| {
            hlt_core::save_new_specification(staged, kind, options)
        })
    })
    .await
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))??;
    open_here(&app, &state, &window, output, None).await
}

/// 닫기(⌘W · 창 닫기 단추 · 앱 끝내기): 화면이 친 글을 다 보낸 뒤 부른다. 고친 것이 있으면 저장을 묻는다.
/// `false` = 취소(창을 두고 앱 끝내기도 멈춘다).
#[tauri::command]
pub async fn editor_close(
    app: AppHandle,
    window: Window,
    state: State<'_, EditorState>,
) -> Result<bool, CoreError> {
    let close = settle_close(&state, confirm_discard(&app, &window, &state))?;
    if close {
        let _ = window.destroy();
    }
    Ok(close)
}

/// 닫으려다 화면이 멈췄다(방금 친 글이 거절돼 까닭을 보여야 한다) — 창을 두고 앱 끝내기도 멈춘다.
#[tauri::command]
pub fn editor_keep_open(state: State<'_, EditorState>) {
    let _ = settle_close(&state, Ok(false));
}

/// 닫기 물음의 답. 창을 두게 됐으면(취소 · 저장 실패) 앱 끝내기도 멈춘다 — 안 멈추면 나중에 탭 하나를 닫을 때
/// 나머지 탭까지 줄줄이 닫힌다.
fn settle_close(state: &EditorState, answer: Result<bool, CoreError>) -> Result<bool, CoreError> {
    if !matches!(answer, Ok(true)) {
        state.quitting.store(false, Ordering::SeqCst);
    }
    answer
}

/// 문서 닫기: 고친 것이 있으면 저장을 묻고 문서만 내린다(창 · 탭은 빈 편집기로 남는다). `false` = 취소.
#[tauri::command]
pub async fn editor_close_document(
    app: AppHandle,
    window: Window,
    state: State<'_, EditorState>,
) -> Result<bool, CoreError> {
    if !confirm_discard(&app, &window, &state)? {
        return Ok(false);
    }
    if let Ok(mut slot) = state.slot(window.label()).lock() {
        slot.swap_session(None);
        slot.set_source(None);
    }
    crate::recovery::discard(&app, window.label());
    crate::recent::changed(&app, None);
    let _ = window.set_title("서안 통특기");
    Ok(true)
}

/// 고친 것이 있으면 「저장 · 저장 안 함 · 취소」를 묻는다. 저장 = 연 HLT 에 덮어쓰기(다른 형식이면 다른 이름으로).
/// `true` = 문서를 내려도 된다.
fn confirm_discard(
    app: &AppHandle,
    window: &Window,
    state: &State<'_, EditorState>,
) -> Result<bool, CoreError> {
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogResult};
    if !state.is_dirty(window.label()) {
        return Ok(true);
    }
    let name = window.title().unwrap_or_default();
    let answer = app
        .dialog()
        .message(format!(
            "「{name}」에 저장하지 않은 고침이 있습니다. 저장할까요?"
        ))
        .title("서안 통특기")
        .parent(window)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            "저장".into(),
            "저장 안 함".into(),
            "취소".into(),
        ))
        .blocking_show_with_result();
    let save = match answer {
        MessageDialogResult::Yes => true,
        MessageDialogResult::No => false,
        MessageDialogResult::Custom(label) if label == "저장" => true,
        MessageDialogResult::Custom(label) if label == "저장 안 함" => false,
        _ => return Ok(false),
    };
    if save && save_current(app, window, state)?.is_none() {
        return Ok(false);
    }
    Ok(true)
}

/// 저장: 연 파일이 HLT 면 그 자리에 덮어쓰고, 제출파일(.fin · .hlz)이나 새 문서면 다른 이름으로 묻는다.
/// `None` = 저장 대화상자를 취소했다.
fn save_current(
    app: &AppHandle,
    window: &Window,
    state: &State<'_, EditorState>,
) -> Result<Option<PathBuf>, CoreError> {
    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogResult};
    let asked = document_id(state, window);
    if with_session(state, window, |session| Ok(session.read_only))? {
        return Err(refused("read_only_save"));
    }
    let (opened, stamp) = state
        .slot(window.label())
        .lock()
        .map(|slot| (slot.source.clone(), slot.stamp))
        .unwrap_or_default();
    let source = opened.clone().filter(|path| {
        path.extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("hlt"))
    });
    let name = stem(&window.title().unwrap_or_default());
    let ask_name = || {
        pick_save_beside(
            app,
            window,
            opened.as_deref(),
            &free_name(opened.as_deref(), &name, false, "_사본", "HLT"),
            "HLT",
        )
    };
    let path = match source {
        // 연 뒤 다른 곳(통특기 · 다른 앱 · 동기화)에서 바뀐 파일이면 덮기 전에 묻는다 — 말없이 덮으면 그쪽 고침이 사라진다.
        Some(path) if changed_since(stamp, &path) => {
            let answer = app
                .dialog()
                .message(format!(
                    "「{}」이(가) 연 뒤에 다른 곳에서 바뀌었습니다.\n덮어쓰면 그쪽에서 고친 것은 이 파일에서 사라집니다(이전 판으로는 남습니다).",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ))
                .title("서안 통특기")
                .parent(window)
                .buttons(MessageDialogButtons::YesNoCancelCustom(
                    "덮어쓰기".into(),
                    "다른 이름으로".into(),
                    "취소".into(),
                ))
                .blocking_show_with_result();
            match answer {
                MessageDialogResult::Yes => path,
                MessageDialogResult::Custom(label) if label == "덮어쓰기" => path,
                MessageDialogResult::No => match ask_name() {
                    Some(path) => path,
                    None => return Ok(None),
                },
                MessageDialogResult::Custom(label) if label == "다른 이름으로" => {
                    match ask_name() {
                        Some(path) => path,
                        None => return Ok(None),
                    }
                }
                _ => return Ok(None),
            }
        }
        Some(path) => path,
        None => {
            let Some(path) = ask_name() else {
                return Ok(None);
            };
            path
        }
    };
    refuse_if_open_elsewhere(state, window, &path)?;
    keep_history(app, &path);
    with_session(state, window, |session| {
        still_open(session, asked)?;
        session.save_over(&path)
    })?;
    saved_to(app, window, state, &path);
    Ok(Some(path))
}

/// 저장한 뒤(⌘S · 「다른 이름으로 저장」 둘 다 여기로): 이 탭은 이제 그 파일의 문서다 — 다음 저장 · 바뀜 확인 · 최근 문서 ·
/// 탭 이름이 모두 그 파일을 따른다. ⛔ 한쪽만 하면 다른 이름으로 저장한 뒤의 ⌘S 가 옛 원본을 덮는다.
fn saved_to(
    app: &AppHandle,
    window: &Window,
    state: &State<'_, EditorState>,
    path: &std::path::Path,
) {
    // 쓰는 사이 창을 닫았으면 적지 않는다(없는 창이 그 파일을 쥐면 다시 열 수 없다).
    if let Ok(mut slot) = state.slot(window.label()).lock()
        && slot.session.is_some()
    {
        crate::source_pane::retarget_logged(app, &mut slot, path.to_path_buf());
    }
    crate::recovery::discard(app, window.label());
    crate::recent::changed(app, Some(path));
    if let Some(name) = path.file_name() {
        let _ = window.set_title(&name.to_string_lossy());
    }
}

/// 자동 저장(고친 뒤 손을 멈추면 화면이 부른다): 고친 것이 있으면 지금 판을 복구본으로 두고, 없으면 복구본을 지운다.
#[tauri::command]
pub async fn editor_autosave(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<(), CoreError> {
    let Some(dir) = crate::recovery::dir(&app) else {
        return Ok(());
    };
    let key = crate::recovery::key(window.label());
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let current = with_session(&state, &window, |session| {
        if session.is_dirty() {
            session.materialize().map(Some)
        } else {
            Ok(None)
        }
    })?;
    match current {
        Some(current) => {
            let entry = crate::recovery::Entry {
                hlt: PathBuf::new(),
                title: window.title().unwrap_or_default(),
                source,
            };
            crate::recovery::store(&dir, &key, &current, &entry)
                .map_err(|_| CoreError::new(ErrorCode::IoError, "autosave", false))
        }
        None => {
            crate::recovery::remove(&dir, &key);
            Ok(())
        }
    }
}

/// 저장(⌘S).
#[tauri::command]
pub async fn editor_save(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    Ok(save_current(&app, &window, &state)?.map(|path| path.display().to_string()))
}

fn stem(name: &str) -> String {
    std::path::Path::new(name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "편집본".into())
}

/// 새 탭(⌘T · ⌘N).
#[tauri::command]
pub async fn editor_new_tab(app: AppHandle, window: Window) -> Result<(), CoreError> {
    new_tab(&app, Some(window.label()), None)
}

/// 이 창에 맡긴 파일(Finder · 다른 탭의 열기)을 연다(없으면 `None`). 경로는 화면이 아니라 운영체제 · 열기 대화상자가 준 것만 쓴다.
#[tauri::command]
pub async fn editor_open_pending(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let label = window.label();
    let Some((path, opening)) = state.begin_pending(label) else {
        return Ok(None);
    };
    let mode = state.take_mode(label);
    let Some(opening) = opening else {
        new_tab_with(window.app_handle(), Some(label), Some(path), mode)?;
        return Ok(None);
    };
    let opened = open_path(&state, &window, path, mode, Some(opening)).await?;
    // 큰 문서 「취소」: 이 문서만 열려고 만든 빈 탭이 남지 않게(다른 창이 있을 때만 닫는다).
    let windows = window.app_handle().webview_windows().len();
    if crate::large_prompt::should_close_empty_tab(opened.is_none(), windows)
        && !state.has_document(label)
    {
        let _ = window.close();
    }
    Ok(opened)
}

/// 문서를 여는 모든 길의 끝. 큰 문서면 묻고(`large_prompt`) 「취소」면 `Ok(None)` — 현재 문서 · 탭은 그대로.
/// `opening` = 빈 창에서 여는 표(끝날 때까지 쥔다). `None` 은 이 창의 문서를 그 자리에서 다시 여는 것(보정서 상태)뿐이다.
async fn open_path(
    state: &State<'_, EditorState>,
    window: &Window,
    path: PathBuf,
    mode: Option<OpenMode>,
    opening: Option<Opening<'_>>,
) -> Result<Option<EditorViewDto>, CoreError> {
    // 읽는 사이 창이 닫혀도 닫힌 창의 문서를 되살리지 않게 자리를 먼저 잡는다(닫히면 이 자리째 버려진다).
    let slot = state.slot(window.label());
    // 표지는 읽기 전에 — 읽는 사이 다른 곳에서 바뀐 것을 저장할 때 알아챈다.
    let stamp = stamp_of(&path);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let opened = path.clone();
    let app = window.app_handle().clone();
    let session = tauri::async_runtime::spawn_blocking(move || {
        crate::large_prompt::open_or_ask(&app, &opened.clone(), || EditorSession::open(&opened))
    })
    .await
    .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "worker", false))??;
    let Some(mut session) = session else {
        return Ok(None);
    };
    // 복구본: 원래 파일에 덮지 않게 「새 문서」로 둔다(저장하면 이름을 묻는다) · 고친 문서로 친다 · 복구본은 이 탭의 것으로 옮긴다
    // (⛔ 바로 지우면 다음 자동 저장까지 고친 것이 메모리에만 있다 — 그 사이 또 끝나면 잃는다).
    let recovered = crate::recovery::entry_of(window.app_handle(), &path);
    if recovered.is_some() {
        session.mark_unsaved();
    }
    // 이전 판: 복구본과 같게 이름 없는 문서로(원본에 덮지 않는다).
    let copy = match &mode {
        Some(OpenMode::Copy(title)) => {
            session.mark_unsaved();
            Some(title.clone())
        }
        _ => None,
    };
    session.read_only = matches!(mode, Some(OpenMode::ReadOnly));
    let read_only = session.read_only;
    let label = title(&session);
    let dto = view(&mut session, label);
    let mut slot = slot
        .lock()
        .map_err(|_| CoreError::new(ErrorCode::VerificationFailed, "editor_lock", false))?;
    // 빈 창에서 열기 시작했는데 그 사이 문서가 생겼으면(표가 막지만 한 번 더) 밀어내지 않고 새 탭에서 연다.
    if opening.is_some() && slot.session.is_some() {
        drop(slot);
        new_tab_with(window.app_handle(), Some(window.label()), Some(path), mode)?;
        return Ok(None);
    }
    slot.swap_session(Some(session));
    slot.set_source((recovered.is_none() && copy.is_none()).then(|| path.clone()));
    slot.stamp = stamp.filter(|_| slot.source.is_some());
    drop(slot);
    if let Some(title) = copy {
        let _ = window.set_title(&title);
        return Ok(Some(dto));
    }
    if let Some(entry) = recovered {
        if let Some(dir) = crate::recovery::dir(window.app_handle())
            && let Err(error) = crate::recovery::adopt(
                &dir,
                &path.file_stem().unwrap_or_default().to_string_lossy(),
                &crate::recovery::key(window.label()),
            )
        {
            let _ = append_log(window.app_handle(), &format!("복구본 옮기기: {error}"));
        }
        let _ = window.set_title(&format!("복구: {}", entry.title));
        return Ok(Some(dto));
    }
    crate::recent::changed(window.app_handle(), Some(&path));
    // 탭 제목 = 파일 이름.
    let _ = window.set_title(&if read_only {
        format!("{name} (읽기 전용)")
    } else {
        name
    });
    Ok(Some(dto))
}

/// 지금 보기(편집 준비가 끝났는지 화면이 물을 때).
#[tauri::command]
pub async fn editor_view(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        let title = title(session);
        Ok(view(session, title))
    })
}

#[tauri::command]
pub async fn editor_page(
    window: Window,
    state: State<'_, EditorState>,
    index: usize,
) -> Result<PlannedPage, CoreError> {
    with_session(&state, &window, |session| {
        session
            .plan
            .pages
            .get(index)
            .cloned()
            .ok_or_else(|| CoreError::new(ErrorCode::PathNotAllowed, "page", false))
    })
}

/// 그림 PNG 바이트(화면에서 Blob URL 로 쓴다).
#[tauri::command]
pub async fn editor_image(
    window: Window,
    state: State<'_, EditorState>,
    object_code: u32,
) -> Result<Response, CoreError> {
    with_session(&state, &window, |session| {
        session
            .image_png(object_code)
            .map(Response::new)
            .ok_or_else(|| CoreError::new(ErrorCode::StructureInvalid, "image", false))
    })
}

#[tauri::command]
pub async fn editor_replace_text(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
    text: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.replace_text(&paragraph_id, &text)?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

/// 문단을 앞 문단에 붙인다(쪽 위 편집의 Backspace · Delete).
#[tauri::command]
pub async fn editor_merge_paragraph(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.merge_with_previous(&paragraph_id)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 여러 문단에 걸친 고르기 지우기(쪽 위 편집).
#[tauri::command]
pub async fn editor_delete_range(
    window: Window,
    state: State<'_, EditorState>,
    from_id: String,
    from_offset: usize,
    to_id: String,
    to_offset: usize,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.delete_range(&from_id, from_offset, &to_id, to_offset)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 문단 정렬(양쪽 · 가운데 · 왼쪽 · 오른쪽) — 커서가 있는 문단 또는 고른 문단들.
#[tauri::command]
pub async fn editor_set_alignment(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_ids: Vec<String>,
    align: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.set_alignment(&borrowed(&paragraph_ids), &align)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

fn borrowed(ids: &[String]) -> Vec<&str> {
    ids.iter().map(String::as_str).collect()
}

/// 문단 왼쪽 여백 한 단 더 · 덜(「들여쓰기」 +800 · 「들여쓰기 취소」 −800) — 커서가 있는 문단 또는 고른 문단들.
#[tauri::command]
pub async fn editor_shift_indent(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_ids: Vec<String>,
    step: i32,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.shift_indent(&borrowed(&paragraph_ids), step)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 강제 쪽나눔(⌘/Ctrl+Enter): 문단 나누기와 같되 둘째 조각이 새 쪽에서 시작한다.
#[tauri::command]
pub async fn editor_replace_text_page_break(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
    text: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.replace_text_with_page_break(&paragraph_id, &text)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 여러 문단에 걸친 고르기의 서식: 문단마다 (id, start, end).
#[tauri::command]
pub async fn editor_toggle_format_spans(
    window: Window,
    state: State<'_, EditorState>,
    spans: Vec<(String, usize, usize)>,
    format: CharacterFormat,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.toggle_format_spans(&spans, format)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 서식째 붙여넣기(클립보드 `text/html` 의 런들): 문단 글의 `offset` 자리.
#[tauri::command]
pub async fn editor_paste_formatted(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
    offset: usize,
    runs: Vec<(String, Vec<CharacterFormat>)>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.paste_formatted(&paragraph_id, offset, &runs)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 복사: 고른 구간을 서식째 HTML 로(클립보드 `text/html`).
#[tauri::command]
pub async fn editor_formatted_html(
    window: Window,
    state: State<'_, EditorState>,
    spans: Vec<(String, usize, usize)>,
) -> Result<String, CoreError> {
    with_session(&state, &window, |session| session.formatted_html(&spans))
}

#[derive(Serialize)]
pub struct ItemInsertedDto {
    pub view: EditorViewDto,
    /// 표제 아래 빈 본문 문단(커서를 둔다).
    pub body: String,
}

/// 식별항목 넣기(우클릭 「식별항목」 · 「도(범위지정)」): 번호마다 【종류 번호】 표제 + 빈 본문 문단(되돌리기 한 번).
#[tauri::command]
pub async fn editor_insert_item(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
    before: bool,
    kind: String,
    numbers: Vec<String>,
) -> Result<ItemInsertedDto, CoreError> {
    with_session(&state, &window, |session| {
        let body = session.insert_items(&paragraph_id, before, &kind, &numbers)?;
        let title = title(session);
        Ok(ItemInsertedDto {
            view: view(session, title),
            body,
        })
    })
}

/// 표준식별항목 넣기: 번호 없는 표제를 작성지침 차례 자리에 + 빈 본문 문단.
#[tauri::command]
pub async fn editor_insert_standard_heading(
    window: Window,
    state: State<'_, EditorState>,
    name: String,
) -> Result<ItemInsertedDto, CoreError> {
    with_session(&state, &window, |session| {
        let body = session.insert_standard_heading(&name)?;
        let title = title(session);
        Ok(ItemInsertedDto {
            view: view(session, title),
            body,
        })
    })
}

/// 서열목록 넣기: ST.26 XML 파일을 고르면(문서 폴더에서 연다) 【서열목록】 · 첨부 줄을 넣는다. 취소면 `None`.
#[tauri::command]
pub async fn editor_insert_sequence_listing(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<ItemInsertedDto>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let mut dialog = file_dialog(&app, &window)
        .set_title("서열목록 파일 고르기(ST.26 XML)")
        .add_filter("서열목록 ST.26(XML)", &["xml", "XML"]);
    if let Some(folder) = source.as_deref().and_then(|path| path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    let Some(path) = dialog
        .blocking_pick_file()
        .and_then(|path| path.into_path().ok())
    else {
        return Ok(None);
    };
    with_session(&state, &window, |session| {
        let body = session.insert_sequence_listing(&path)?;
        let title = title(session);
        Ok(Some(ItemInsertedDto {
            view: view(session, title),
            body,
        }))
    })
}

/// 수식·화학식 넣기: 화면 편집기가 그린 PNG(base64) · 표시 크기 pt.
#[tauri::command]
pub async fn editor_insert_figure(
    window: Window,
    state: State<'_, EditorState>,
    after: String,
    kind: FigureKind,
    png_base64: String,
    width_pt: f64,
    height_pt: f64,
) -> Result<EditorViewDto, CoreError> {
    let png = base64::engine::general_purpose::STANDARD
        .decode(png_base64)
        .map_err(|_| CoreError::new(ErrorCode::StructureInvalid, "figure_png", false))?;
    with_session(&state, &window, |session| {
        session.insert_figure(&after, kind, png, width_pt, height_pt)?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

/// 그림 크기 바꾸기(비율 잠금): 판독 그림 id · 배율.
#[tauri::command]
pub async fn editor_resize_image(
    window: Window,
    state: State<'_, EditorState>,
    image: String,
    scale: f64,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.resize_image(&image, scale)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

#[derive(serde::Serialize)]
pub struct ReviewReadDto {
    #[serde(flatten)]
    report: hlt_core::ReviewReport,
    /// 오기 후보마다 지금 문서에서 걸릴 곳 수.
    matches: Vec<usize>,
}

/// 보정안 불러오기 ①: OA 검토보고서(docx)를 골라 읽는다(문서 폴더에서 연다 · 취소면 `None`).
#[tauri::command]
pub async fn editor_read_review(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<ReviewReadDto>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let mut dialog = file_dialog(&app, &window)
        .set_title("OA 검토보고서 고르기")
        .add_filter("Word(docx)", &["docx"]);
    if let Some(folder) = source.as_deref().and_then(|path| path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    let Some(path) = dialog
        .blocking_pick_file()
        .and_then(|path| path.into_path().ok())
    else {
        return Ok(None);
    };
    let report = hlt_core::read_review_report(&path)?;
    let matches = with_session(&state, &window, |session| {
        Ok(report
            .notes
            .iter()
            .map(|note| session.review_note_matches(note))
            .collect())
    })?;
    Ok(Some(ReviewReadDto { report, matches }))
}

#[derive(serde::Serialize)]
pub struct ReviewAppliedDto {
    view: EditorViewDto,
    outcome: hlt_core::ReviewOutcome,
}

/// 보정안 불러오기 ②: 고른 보정안의 청구항 · 고른 오기 정정을 한 번의 고침으로 건다.
#[tauri::command]
pub async fn editor_apply_review(
    window: Window,
    state: State<'_, EditorState>,
    claims: Vec<hlt_core::ProposedClaim>,
    tracked: bool,
    notes: Vec<hlt_core::DescriptionNote>,
) -> Result<ReviewAppliedDto, CoreError> {
    with_session(&state, &window, |session| {
        let outcome = session.apply_review(&claims, tracked, &notes)?;
        let title = title(session);
        Ok(ReviewAppliedDto {
            view: view(session, title),
            outcome,
        })
    })
}

/// 보정 표시: 최종본(.fin)으로 연 문서만(아니면 `null`) · 첫 판에 견준 바뀐 글.
#[tauri::command]
pub async fn editor_amendment_marks(
    window: Window,
    state: State<'_, EditorState>,
    original: Option<bool>,
    file: Option<bool>,
) -> Result<Option<hlt_core::AmendmentMarks>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(if file.unwrap_or(false) {
            session.amendment_marks_against_file()
        } else {
            session.amendment_marks_from(original.unwrap_or(false))
        })
    })
}

/// 보정 표시 기준 「다른 파일…」: 견줄 HLT · fin 을 골라 연다(사본 · 원본은 안 건드린다). 고른 파일 이름(취소 = `null`).
#[tauri::command]
pub async fn editor_compare_pick(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    let Some(path) = file_dialog(&app, &window)
        .add_filter("HLT · 최종본 · 워드", &["HLT", "hlt", "fin", "hlz", "docx"])
        .blocking_pick_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    // 큰 문서면 묻는다 — 「취소」면 기준을 바꾸지 않고 `null`.
    let asked = crate::large_prompt::open_or_ask(&app, &path, || {
        with_session(&state, &window, |session| session.compare_with(&path))
    })?;
    if asked.is_none() {
        return Ok(None);
    }
    Ok(path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned()))
}

/// 보정 표시 기준 「이전 판…」: 이전 판 하나(목록 차례)를 견줄 기준으로 푼다(사본 · 보관본은 안 건드린다).
/// 돌려주는 글 = 「이전 판 — 저장 시각」. 경로는 화면에서 받지 않는다(목록을 다시 만들어 차례로 고른다).
#[tauri::command]
pub async fn editor_compare_history(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    index: usize,
) -> Result<Option<String>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone())
        .ok_or_else(|| refused("history_none"))?;
    let root = crate::history::root(&app).ok_or_else(|| refused("history_none"))?;
    let kept = crate::history::list(&root, &source)
        .into_iter()
        .nth(index)
        .ok_or_else(|| refused("history_none"))?;
    let asked = crate::large_prompt::open_or_ask(&app, &kept.path, || {
        with_session(&state, &window, |session| session.compare_with(&kept.path))
    })?;
    if asked.is_none() {
        return Ok(None);
    }
    Ok(Some(format!("이전 판 — {}", kept.saved)))
}

/// 보정 근거 초안: 최종본(.fin)으로 연 문서만(아니면 `null`).
#[tauri::command]
pub async fn editor_amendment_basis(
    window: Window,
    state: State<'_, EditorState>,
    original: Option<bool>,
) -> Result<Option<Vec<hlt_core::ClaimBasis>>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(session.amendment_basis_from(original.unwrap_or(false)))
    })
}

/// 청구항 인용 검사(보정서를 만들기 전에 화면이 묻는다).
#[tauri::command]
pub async fn editor_claim_issues(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<hlt_core::CitationIssue>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(session.claim_citation_issues())
    })
}

/// 청구항 나무: 항마다 인용하는 앞 항(빈 = 독립항).
#[tauri::command]
pub async fn editor_claim_parents(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<std::collections::BTreeMap<u32, Vec<u32>>, CoreError> {
    with_session(&state, &window, |session| Ok(session.claim_parents()))
}

/// 제출 전 점검(제출파일 직전). 표 칸 글 · 글자 서식은 편집 모델이 있어야 봐서 다 될 때까지 기다린다 — 끝내 못 만들었으면
/// 볼 수 있는 것만 본다(제출파일 만들기를 막지 않는다).
#[tauri::command]
pub async fn editor_submission_checks(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<hlt_core::SubmitIssue>, CoreError> {
    with_session(&state, &window, |session| {
        session.wait_ready().ok();
        Ok(session.submission_checks())
    })
}

#[derive(Serialize)]
pub struct LiveChecksDto {
    pub revision: u64,
    pub issues: Vec<hlt_core::LiveIssue>,
}

/// 상시 점검(편집하는 동안) — 문서를 바꾸지 않는다.
#[tauri::command]
pub async fn editor_live_checks(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<LiveChecksDto, CoreError> {
    with_session(&state, &window, |session| {
        Ok(LiveChecksDto {
            revision: session.revision(),
            issues: session.live_checks(),
        })
    })
}

/// 그림 바꾸기(도면 보정): JPG · TIFF 를 골라 판독 그림 `image` 자리에 · 고르기를 취소하면 문서는 그대로.
#[tauri::command]
pub async fn editor_replace_picture(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    image: String,
) -> Result<EditorViewDto, CoreError> {
    let bytes = pick_picture(&app, &state, &window)?;
    with_session(&state, &window, |session| {
        if let Some(bytes) = &bytes {
            session.replace_picture(&image, bytes)?;
        }
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 그림 파일(JPG · TIFF) 고르기 — 문서 폴더에서 연다 · 취소면 `None`.
fn pick_picture(
    app: &AppHandle,
    state: &State<'_, EditorState>,
    window: &Window,
) -> Result<Option<Vec<u8>>, CoreError> {
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let mut dialog =
        file_dialog(app, window).add_filter("그림(JPG · TIFF)", &["jpg", "jpeg", "tif", "tiff"]);
    if let Some(folder) = source.as_deref().and_then(|path| path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    dialog
        .blocking_pick_file()
        .and_then(|path| path.into_path().ok())
        .map(|path| {
            std::fs::read(&path).map_err(|_| CoreError::new(ErrorCode::IoError, "picture", false))
        })
        .transpose()
}

/// 그림 파일 넣기: JPG · TIFF 를 골라 `after` 문단 뒤에 그림 문단으로 — `offset` 이 있으면 `after` 는 표 칸이고 칸 글의 그 자리에.
/// 고르기를 취소하면 문서는 그대로.
#[tauri::command]
pub async fn editor_insert_picture(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    after: String,
    offset: Option<usize>,
) -> Result<EditorViewDto, CoreError> {
    let bytes = pick_picture(&app, &state, &window)?;
    with_session(&state, &window, |session| {
        if let Some(bytes) = &bytes {
            match offset {
                Some(offset) => session.insert_picture_in_cell(&after, offset, bytes)?,
                None => session.insert_picture(&after, bytes)?,
            }
        }
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 글자 서식 켜기/끄기(문단 글 [start, end) · 그림 = 한 칸).
#[tauri::command]
pub async fn editor_toggle_format(
    window: Window,
    state: State<'_, EditorState>,
    paragraph_id: String,
    start: usize,
    end: usize,
    format: CharacterFormat,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.toggle_format(&paragraph_id, start, end, format)?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

#[tauri::command]
pub async fn editor_find(
    window: Window,
    state: State<'_, EditorState>,
    query: hlt_core::FindQuery,
) -> Result<Vec<hlt_core::FindMatch>, CoreError> {
    with_session(&state, &window, |session| session.find_checked(&query))
}

/// 바꾸기 · 모두 바꾸기(한 번에 다시 굽는다 · 되돌리기 한 번).
#[tauri::command]
pub async fn editor_replace(
    window: Window,
    state: State<'_, EditorState>,
    matches: Vec<hlt_core::FindMatch>,
    replacement: String,
    format: hlt_core::ReplaceFormat,
    pattern: Option<hlt_core::FindQuery>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        // 정규식으로 찾았으면 `$1` 을 찾은 글마다 채운다.
        match pattern.filter(|query| query.regex) {
            Some(query) => session.replace_pattern(&matches, &query, &replacement, format)?,
            None => session.replace(&matches, &replacement, format)?,
        };
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

#[tauri::command]
pub async fn editor_cell_text(
    window: Window,
    state: State<'_, EditorState>,
    cell_id: String,
) -> Result<String, CoreError> {
    with_session(&state, &window, |session| {
        session
            .cell_text(&cell_id)
            .ok_or_else(|| CoreError::new(ErrorCode::StructureInvalid, "cell", false))
    })
}

#[tauri::command]
pub async fn editor_replace_cell_text(
    window: Window,
    state: State<'_, EditorState>,
    cell_id: String,
    text: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.replace_cell_text(&cell_id, &text)?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

#[derive(Serialize)]
pub struct TableInsertedDto {
    pub view: EditorViewDto,
    /// 새 표 첫 칸(화면이 칸 창을 연다).
    pub cell: String,
}

/// 표 그리기: `after` 문단 뒤에 `rows`×`columns` 새 표.
#[tauri::command]
pub async fn editor_insert_table(
    window: Window,
    state: State<'_, EditorState>,
    after: String,
    rows: u32,
    columns: u32,
) -> Result<TableInsertedDto, CoreError> {
    with_session(&state, &window, |session| {
        let cell = session.insert_table(&after, rows, columns)?;
        let title = title(session);
        Ok(TableInsertedDto {
            view: view(session, title),
            cell,
        })
    })
}

/// 표 편집 하나(줄 · 칸 넣기/지우기 · 합치기 · 나누기).
#[tauri::command]
pub async fn editor_table_edit(
    window: Window,
    state: State<'_, EditorState>,
    operation: hlt_core::TableOperation,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.table_edit(operation)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

#[tauri::command]
pub async fn editor_delete_table(
    window: Window,
    state: State<'_, EditorState>,
    table_id: String,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.delete_table(&table_id)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 칸의 표 격자 자리(우클릭 「표」 메뉴가 쓴다 · 병합에 덮인 칸이면 null).
#[tauri::command]
pub async fn editor_cell_position(
    window: Window,
    state: State<'_, EditorState>,
    cell_id: String,
) -> Result<Option<hlt_core::CellPosition>, CoreError> {
    with_session(&state, &window, |session| {
        Ok(session.cell_position(&cell_id))
    })
}

#[tauri::command]
pub async fn editor_undo(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.undo()?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

#[tauri::command]
pub async fn editor_redo(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.redo()?;
        {
            let title = title(session);
            Ok(view(session, title))
        }
    })
}

/// 화면의 실패 한 줄을 앱 기록 폴더의 `editor.log` 에 덧붙인다(시각 · 내용).
/// 맥 `~/Library/Logs/<앱 id>` · 윈도 `%LOCALAPPDATA%\<앱 id>\logs`.
#[tauri::command]
pub async fn editor_log(app: AppHandle, line: String) -> Result<(), CoreError> {
    append_log(&app, &line)
}

/// `editor.log` 에 한 줄(Rust 쪽 실패도 같은 파일에 남긴다).
pub fn append_log(app: &AppHandle, line: &str) -> Result<(), CoreError> {
    use std::io::Write;
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|_| CoreError::new(ErrorCode::IoError, "editor_log", false))?;
    std::fs::create_dir_all(&dir)
        .and_then(|_| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("editor.log"))
        })
        .and_then(|mut file| writeln!(file, "{} {line}", chrono::Local::now().to_rfc3339()))
        .map_err(|_| CoreError::new(ErrorCode::IoError, "editor_log", false))
}

fn pick_save(app: &AppHandle, window: &Window, name: &str, extension: &str) -> Option<PathBuf> {
    pick_save_beside(app, window, None, name, extension)
}

/// 저장 자리를 묻는다 — 처음 보이는 폴더 = `beside`(이 탭의 파일)가 있는 폴더.
fn pick_save_beside(
    app: &AppHandle,
    window: &Window,
    beside: Option<&std::path::Path>,
    name: &str,
    extension: &str,
) -> Option<PathBuf> {
    let mut dialog = file_dialog(app, window)
        .set_file_name(file_name_from_title(name))
        .add_filter(extension, &[extension]);
    if let Some(folder) = beside
        .and_then(std::path::Path::parent)
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        dialog = dialog.set_directory(folder);
    }
    dialog.blocking_save_file()?.into_path().ok()
}

/// 탭 이름에서 온 기본 이름에서 쌍점을 뺀다 — 복구본 · 이전 판의 탭 이름은 「복구: 명세서」 꼴인데 윈도의 파일 이름에는 쌍점을 못 쓴다.
fn file_name_from_title(name: &str) -> String {
    name.replace(':', "")
}

/// 저장 대화상자의 기본 이름의 앞부분: 이 탭의 파일 이름(파일이 없는 문서면 `fallback`).
fn source_stem(source: Option<&std::path::Path>, fallback: &str) -> String {
    source
        .and_then(std::path::Path::file_stem)
        .map_or(fallback.into(), |stem| stem.to_string_lossy())
        .into_owned()
}

/// 저장 대화상자에 권할 이름: `beside`(이 탭의 파일)의 폴더에 같은 이름이 없으면 `<stem>.<확장자>`, 이미 있거나 사본(`copy`)이면
/// `mark` 를 붙인 빈 이름(`명세서_사본` · `명세서_사본 2` …). 있는 이름을 권하면 Enter 두 번에 원본 · 앞 사본 · 원고가 덮인다.
fn free_name(
    beside: Option<&std::path::Path>,
    stem: &str,
    copy: bool,
    mark: &str,
    extension: &str,
) -> String {
    let folder = beside.and_then(std::path::Path::parent);
    let free = |name: &String| folder.is_none_or(|folder| !folder.join(name).exists());
    let plain = file_name_from_title(&format!("{stem}.{extension}"));
    if !copy && free(&plain) {
        return plain;
    }
    // 사본의 사본은 번호만 올린다(「명세서_사본_사본」이 되지 않게).
    let base = stem
        .rsplit_once(mark)
        .filter(|(_, rest)| {
            rest.is_empty()
                || rest
                    .strip_prefix(' ')
                    .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .map_or(stem, |(base, _)| base);
    let first = format!("{base}{mark}.{extension}");
    std::iter::once(first)
        .chain((2..1000).map(|n| format!("{base}{mark} {n}.{extension}")))
        .map(|name| file_name_from_title(&name))
        .find(free)
        .unwrap_or(plain)
}

/// 다른 이름으로 저장 — 덮어쓰기는 저장 대화상자가 이미 물었다(`save_over` = 옆 임시 파일에 쓴 뒤 바꿔 끼운다).
/// 그 뒤로는 새 파일의 문서다(⌘S 는 새 파일에 쓰고 원본은 그대로 남는다).
#[tauri::command]
pub async fn editor_save_as(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    let asked = document_id(&state, &window);
    let (source, read_only) = state
        .slot(window.label())
        .lock()
        .map(|slot| {
            (
                slot.source.clone(),
                slot.session
                    .as_ref()
                    .is_some_and(|session| session.read_only),
            )
        })
        .unwrap_or_default();
    // 읽기 전용(원본 보호)이면 원본 이름이 비어 있어도 사본 이름을 권한다.
    let stem = source_stem(source.as_deref(), "편집본");
    let name = free_name(source.as_deref(), &stem, read_only, "_사본", "HLT");
    let Some(path) = pick_save_beside(&app, &window, source.as_deref(), &name, "HLT") else {
        return Ok(None);
    };
    refuse_if_open_elsewhere(&state, &window, &path)?;
    keep_history(&app, &path);
    with_session(&state, &window, |session| {
        still_open(session, asked)?;
        session.save_over(&path)?;
        // 읽기 전용 문서는 사본을 만들면 그 사본을 고치는 문서가 된다(원본은 그대로).
        session.read_only = false;
        Ok(())
    })?;
    saved_to(&app, &window, &state, &path);
    Ok(Some(path.display().to_string()))
}

/// 인쇄 PDF. 글꼴 = 사용자 시스템 바탕체(동봉하지 않는다).
#[tauri::command]
pub async fn editor_print_pdf(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    let asked = document_id(&state, &window);
    let font = system_batang().ok_or_else(|| {
        let mut error = CoreError::new(ErrorCode::IoError, "font_batang_missing", false);
        error
            .details
            .insert("reason".into(), "font_batang_missing".into());
        error
    })?;
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let name = format!("{}.pdf", source_stem(source.as_deref(), "인쇄"));
    let Some(path) = pick_save_beside(&app, &window, source.as_deref(), &name, "pdf") else {
        return Ok(None);
    };
    // 덮어쓰기는 저장 대화상자가 이미 물었다.
    let pdf = with_session(&state, &window, |session| {
        still_open(session, asked)?;
        session.print_pdf(font, 1)
    })?;
    write_replacing(&path, &pdf)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "print_pdf", false))?;
    Ok(Some(path.display().to_string()))
}

/// Word(.docx)로 저장 — 표제는 나오고 식별번호는 안 나온다.
#[tauri::command]
pub async fn editor_export_docx(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    let asked = document_id(&state, &window);
    // 기본 이름 · 자리 = 연 HLT 와 같게(이름.docx). 그 이름의 Word 가 이미 있으면(HLT 를 만든 원고일 수 있다) 「_편집본」을 붙인다.
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let stem = source_stem(source.as_deref(), "편집본");
    let name = free_name(source.as_deref(), &stem, false, "_편집본", "docx");
    let Some(path) = pick_save_beside(&app, &window, source.as_deref(), &name, "docx") else {
        return Ok(None);
    };
    // 덮어쓰기는 저장 대화상자가 이미 물었다.
    let docx = with_session(&state, &window, |session| {
        still_open(session, asked)?;
        session.docx()
    })?;
    write_replacing(&path, &docx)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "export_docx", false))?;
    Ok(Some(path.display().to_string()))
}

/// 제출파일 만들기(통특기 「제출파일 생성」): 지금 판 → KIPO XML + 도면 → `.hlz` → `.fin`. 이름 = 고른 파일 이름.
#[tauri::command]
pub async fn editor_export_fin(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<String>, CoreError> {
    // 통특기와 같은 차례: `.hlz` 자리를 묻고 `.hlz` 를 먼저 쓴 뒤 `.fin` 을 만든다.
    // `.fin` 은 통특기가 `C:\KIPONET\NKEditor\Data\Fin\<이름>.fin` 에 두지만 맥엔 그 자리가 없어 `.hlz` 옆에 둔다.
    let asked = document_id(&state, &window);
    let source = state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone());
    let default_name = source
        .as_deref()
        .and_then(|path| path.file_stem())
        .and_then(|stem| stem.to_str())
        .unwrap_or("제출")
        .to_string();
    let mut dialog = file_dialog(&app, &window)
        .set_file_name(format!("{default_name}.hlz"))
        .add_filter("hlz", &["hlz"]);
    if let Some(folder) = source.as_deref().and_then(|path| path.parent()) {
        dialog = dialog.set_directory(folder);
    }
    let Some(picked) = dialog
        .blocking_save_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    let hlz_path = picked.with_extension("hlz");
    let path = hlz_path.with_extension("fin");
    // 의견서(문서 종류 7)는 `.hlz` 만 낸다 — 특허로에 의견서 hlz 를 올린다(최종본 .fin 은 명세서 몫 · 사용자 2026-10-16).
    let opinion = with_session(&state, &window, |session| {
        Ok(session.document.summary.document_type_raw & 0x7fff == 7)
    })?;
    // 저장 창이 덮어쓰기를 물은 것은 고른 그 파일뿐 — 옆 `.fin`(· 확장자를 붙여 바뀐 `.hlz`)이 이미 있으면 여기서 묻는다.
    let unasked: Vec<String> = [
        (hlz_path != picked).then_some(&hlz_path),
        (!opinion).then_some(&path),
    ]
    .into_iter()
    .flatten()
    .filter(|candidate| candidate.exists())
    .filter_map(|candidate| {
        candidate
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    })
    .collect();
    if !unasked.is_empty()
        && !app
            .dialog()
            .message(format!(
                "{} 이(가) 이미 있습니다. 덮어쓸까요?",
                unasked.join(" · ")
            ))
            .title("제출파일")
            .parent(&window)
            .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                "덮어쓰기".into(),
                "취소".into(),
            ))
            .blocking_show()
    {
        return Ok(None);
    }
    let stem = hlz_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("submission")
        .to_string();
    let now = chrono::Local::now();
    let source = with_session(&state, &window, |session| {
        still_open(session, asked)?;
        session.materialize()
    })?;
    let export = hlt_core::export_fin_path(
        &source,
        &hlt_core::KipoExportOptions::default(),
        &hlt_core::FinExportOptions {
            hlz_name: format!("{stem}.hlz"),
            app_date: now.format("%Y-%m-%d").to_string(),
            app_time: now.timestamp().to_string(),
            image_time: now.format("%Y:%m:%d %H:%M:%S").to_string(),
            amendments: Vec::new(),
        },
    )?;
    // 있던 제출파일 · 최종본(보정서가 들어 있을 수 있다 — 다시 만들 수 없다)은 이전 판으로 남긴다.
    keep_history(&app, &hlz_path);
    write_replacing(&hlz_path, &export.hlz)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "export_hlz", false))?;
    if opinion {
        return Ok(Some(hlz_path.display().to_string()));
    }
    keep_history(&app, &path);
    write_replacing(&path, &export.fin)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "export_fin", false))?;
    Ok(Some(path.display().to_string()))
}

/// 보정서생성 결과(보정서 · 갱신한 최종본 · 차수 · 항목 · 보기 HLT).
#[derive(Debug, Clone, serde::Serialize)]
pub struct AmendmentDoneDto {
    pub dta: String,
    pub fin: String,
    /// 보정서 차수(1차 · 2차 …).
    pub order: u32,
    pub items: Vec<hlt_core::AmendmentItem>,
    /// 바뀌었지만 보정서에 담기지 않은 항목(대표도 등) — 화면이 통특기에서 보정하라고 알린다.
    pub not_included: Vec<String>,
    /// 보정서 보기(.HLT · dta 옆 · 읽기 전용 새 탭으로 연다). 못 만들었으면 `None`(보정서는 그대로 낸다).
    pub view: Option<String>,
}

/// 보정서생성(통특기 「보정서생성」): 최종본(.fin)으로 연 문서만. 보정서 파일 이름을 묻고(기본 `<문서>.dta` ·
/// fin 폴더) `.dta` 를 그 자리에 쓰고, **연 `.fin` 을 그 자리에서** 보정서를 더한 판으로 바꾼다(통특기도 그렇다).
/// 문서는 고친 상태 그대로 둔다(통특기도 닫을 때 저장을 묻는다). 고친 것이 없으면 `amendment_empty`(「변경된 내용이 없습니다」).
#[tauri::command]
pub async fn editor_export_amendment(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
) -> Result<Option<AmendmentDoneDto>, CoreError> {
    // 최종본(.fin)으로 연 문서는 그 fin · 저장해 둔 문서파일(.HLT)이면 통특기처럼 보정대상 최종본을 고른다.
    let asked = document_id(&state, &window);
    let (source, stamp) = state
        .slot(window.label())
        .lock()
        .map(|slot| (slot.source.clone(), slot.stamp))
        .unwrap_or_default();
    let is_fin = |path: &PathBuf| {
        path.extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("fin"))
    };
    let fin = match source.clone().filter(is_fin) {
        Some(fin) => fin,
        None => {
            if source.is_none() {
                let mut error =
                    CoreError::new(ErrorCode::UnsupportedFormat, "export_amendment", false);
                error
                    .details
                    .insert("reason".into(), "amendment_needs_final".into());
                return Err(error);
            }
            let mut picker = file_dialog(&app, &window)
                .set_title("보정대상 최종본 선택")
                .add_filter("최종본", &["fin"]);
            if let Some(folder) = source.as_deref().and_then(std::path::Path::parent) {
                picker = picker.set_directory(folder);
            }
            let Some(fin) = picker
                .blocking_pick_file()
                .and_then(|picked| picked.into_path().ok())
            else {
                return Ok(None);
            };
            fin
        }
    };
    // 연 뒤 다른 곳(통특기 · 동기화)에서 바뀐 최종본이면 먼저 묻는다 — 화면의 글은 바뀌기 전 최종본에서 고친 것이다.
    if source.as_ref() == Some(&fin)
        && changed_since(stamp, &fin)
        && !app
            .dialog()
            .message(format!(
                "「{}」이(가) 연 뒤에 다른 곳에서 바뀌었습니다.\n그대로 만들면 바뀐 최종본에 견준 보정서가 됩니다(지금 최종본은 이전 판으로 남습니다). 계속할까요?",
                fin.file_name().unwrap_or_default().to_string_lossy()
            ))
            .title("보정서 만들기")
            .parent(&window)
            .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
                "그대로 만들기".into(),
                "취소".into(),
            ))
            .blocking_show()
    {
        return Ok(None);
    }
    let mut dialog = file_dialog(&app, &window)
        .set_title("보정서 파일이름 입력")
        // 앞 차수 보정서가 그 이름으로 있기 쉽다 — 권한 이름 그대로 Enter 를 누르면 그 파일이 덮인다.
        .set_file_name(free_name(
            Some(&fin),
            &stem(&window.title().unwrap_or_default()),
            false,
            "_보정",
            "dta",
        ))
        .add_filter("DTA", &["dta"]);
    if let Some(folder) = fin.parent() {
        dialog = dialog.set_directory(folder);
    }
    let Some(dta_path) = dialog
        .blocking_save_file()
        .and_then(|picked| picked.into_path().ok())
    else {
        return Ok(None);
    };
    let dta_name = dta_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| CoreError::new(ErrorCode::PathNotAllowed, "export_amendment", false))?;
    let now = chrono::Local::now();
    // 식별번호는 편집 세션이 든다(서안이 구운 HLT 에는 실리지 않는다) — 같이 넘겨야 문단을 나누고 지운 보정이 번호대로 간다.
    let (after, numbers) = with_session(&state, &window, |session| {
        still_open(session, asked)?;
        Ok((session.materialize()?, session.paragraph_numbers()))
    })?;
    let export = hlt_core::export_amendment_from_fin(
        &fin,
        &after,
        &dta_name,
        &now.format("%Y-%m-%d").to_string(),
        &hlt_core::KipoExportOptions {
            paragraph_numbers: numbers,
            ..Default::default()
        },
        &hlt_core::AmendmentOptions {
            // 비우면 차수로 매긴다(첫 보정서 002 · 실물 320/320) — 기본값 003 은 CLI 비 fin 경로용.
            dta_version: String::new(),
            image_time: now.format("%Y:%m:%d %H:%M:%S").to_string(),
            ..hlt_core::AmendmentOptions::default()
        },
    )?;
    let io = |_| CoreError::new(ErrorCode::IoError, "export_amendment", false);
    keep_history(&app, &dta_path);
    write_replacing(&dta_path, &export.dta).map_err(io)?;
    // 연 fin 을 그 자리에서 바꾼다(통특기 보정서생성도 그렇다) — 바꾸기 전 최종본은 이전 판으로 남긴다.
    keep_history(&app, &fin);
    write_replacing(&fin, &export.fin).map_err(io)?;
    // 우리가 바꾼 것이다 — 다음 보정서 때 「다른 곳에서 바뀌었다」고 묻지 않게 표지를 새로 적는다.
    if let Ok(mut slot) = state.slot(window.label()).lock()
        && slot.source.as_deref() == Some(fin.as_path())
    {
        slot.stamp = stamp_of(&fin);
    }
    // 보정서 보기: dta 내용을 HLT 로 구워 읽기 전용 새 탭에 연다(통특기도 생성 뒤 보정서를 읽기 전용으로 보여 준다).
    // 덤이라 못 만들어도 보정서는 낸다 · 다른 탭에 그 파일이 열려 있으면 덮지 않는다.
    let items = hlt_core::amendment_items(&export.xml);
    let view_path = dta_path.with_file_name(format!("{}_보정서.HLT", stem(&dta_name)));
    let view = (state.window_of(&view_path).is_none()
        && source.as_deref() != Some(view_path.as_path()))
    .then(|| {
        // 같은 이름의 파일이 이미 있으면(사용자가 고치던 것일 수 있다) 이전 판으로 남기고 바꾼다.
        keep_history(&app, &view_path);
        bake_replacing(&view_path, |staged| {
            hlt_core::amendment_hlt_from_items(&items, staged)
        })
    })
    .and_then(Result::ok)
    .filter(|()| {
        new_tab_with(
            &app,
            Some(window.label()),
            Some(view_path.clone()),
            Some(OpenMode::ReadOnly),
        )
        .is_ok()
    })
    .map(|()| view_path.display().to_string());
    Ok(Some(AmendmentDoneDto {
        view,
        dta: dta_path.display().to_string(),
        fin: fin.display().to_string(),
        order: amendment_order(&export.xml),
        items,
        not_included: export.not_included,
    }))
}

/// 이 탭이 최종본(.fin)으로 연 문서면 그 fin(아니면 `amendment_needs_final`).
fn opened_fin(state: &State<'_, EditorState>, window: &Window) -> Result<PathBuf, CoreError> {
    state
        .slot(window.label())
        .lock()
        .ok()
        .and_then(|slot| slot.source.clone())
        .filter(|path| {
            path.extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case("fin"))
        })
        .ok_or_else(|| refused("fin_states_need_final"))
}

/// 보정서 상태(통특기 최종본 불러오기 「상태 변경」): 연 최종본에 든 보정서 · 제출/제외.
#[tauri::command]
pub async fn editor_fin_amendments(
    window: Window,
    state: State<'_, EditorState>,
) -> Result<Vec<hlt_core::FinAmendmentStatus>, CoreError> {
    hlt_core::fin_amendments(&opened_fin(&state, &window)?)
}

/// 보정서 상태 바꾸기: 고친 것이 있으면 저장을 묻고(취소 = `None`) · 이전 판을 남긴 뒤 최종본을 그 자리에서 바꾸고 다시 연다
/// (기준이 바뀌었으니 화면도 새 기준으로).
#[tauri::command]
pub async fn editor_set_fin_amendments(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    states: Vec<(String, hlt_core::AmendmentState)>,
) -> Result<Option<EditorViewDto>, CoreError> {
    let fin = opened_fin(&state, &window)?;
    if !confirm_discard(&app, &window, &state)? {
        return Ok(None);
    }
    let bytes = hlt_core::set_fin_amendment_states(&fin, &states)?;
    keep_history(&app, &fin);
    write_replacing(&fin, &bytes)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "fin_amendments", false))?;
    open_path(&state, &window, fin, None, None).await
}

/// 보정 전후 대비표(워드): 고른 기준(`base` — `None` = 연 상태(최종본 · 보정서 기준) · `"file"` = 고른 파일 · 이전 판 · 워드 ·
/// `"original"` · `"opened"`)에 견준 바뀐 항목 · 보정 전 · 보정 후. 저장 자리를 묻는다. `base_name` = 제목에 쓸 기준 이름.
/// 견줄 것이 없으면 `amendment_table_no_base` · 바뀐 곳이 없으면 `amendment_table_empty`(`None` 길은 옛 그대로) · 고르기를 취소하면 `None`.
#[tauri::command]
pub async fn editor_export_comparison_table(
    window: Window,
    app: AppHandle,
    state: State<'_, EditorState>,
    base: Option<String>,
    base_name: Option<String>,
) -> Result<Option<String>, CoreError> {
    let (rows, word) = with_session(&state, &window, |session| {
        let rows = match base.as_deref() {
            None => session.amendment_table(),
            Some(base) => session.amendment_table_against(base),
        };
        Ok((
            rows,
            base.as_deref() == Some("file") && session.compared_is_word(),
        ))
    })?;
    let rows = rows.ok_or_else(|| {
        refused(if base.is_some() {
            "amendment_table_no_base"
        } else {
            "amendment_table_empty"
        })
    })?;
    if rows.is_empty() {
        return Err(refused("amendment_table_empty"));
    }
    let name = stem(&window.title().unwrap_or_default());
    let Some(path) = pick_save(&app, &window, &format!("{name}_대비표.docx"), "docx") else {
        return Ok(None);
    };
    let bytes = hlt_core::comparison_table_docx(
        &table_title(&name, base.as_deref(), base_name.as_deref(), word),
        &rows,
    )?;
    write_replacing(&path, &bytes)
        .map_err(|_| CoreError::new(ErrorCode::IoError, "comparison_table", false))?;
    Ok(Some(path.display().to_string()))
}

/// 대비표 제목: 기준을 안 고른 길(`base` 없음)은 옛 제목 그대로 · 고른 기준은 이름을 밝히고, 워드면 그림을 견주지 않았음을 덧붙인다.
fn table_title(name: &str, base: Option<&str>, base_name: Option<&str>, word: bool) -> String {
    let Some(base) = base else {
        return format!("보정 전후 대비표 — {name}");
    };
    let label = match (base, base_name) {
        ("original", _) => "원출원",
        ("opened", _) => "연 뒤 고친 것",
        (_, Some(given)) if !given.is_empty() => given,
        _ => "다른 파일",
    };
    let mut title = format!("전후 대비표 — {name}(기준: {label})");
    if word {
        title.push_str(" — 워드에는 그림이 없어 도면 항목은 견주지 않았습니다.");
    }
    title
}

/// 있는 파일도 덮는다 — 옆 임시 파일(`이름.확장자.tmp`)에 다 쓴 뒤 바꿔 끼워, 실패해도 반쯤 쓴 파일 대신 옛 파일이 남는다.
fn write_replacing(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = std::path::Path::new(&temporary);
    std::fs::write(temporary, bytes)
        .and_then(|()| hlt_core::replace_file(temporary, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(temporary);
        })
}

/// 새 `.HLT` 굽기(코어는 있는 파일을 거절한다)를 덮어쓰기로 — 덮어쓰기는 저장 대화상자가 이미 물었다.
/// 옆 임시 파일(`이름.seoan-tmp.HLT`)에 구운 뒤 바꿔 끼워, 실패해도 옛 파일이 남는다.
fn bake_replacing(
    path: &std::path::Path,
    bake: impl FnOnce(&std::path::Path) -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    let staged = path.with_extension("seoan-tmp.HLT");
    let _ = std::fs::remove_file(&staged);
    let baked = bake(&staged).and_then(|()| {
        hlt_core::replace_file(&staged, path)
            .map_err(|_| CoreError::new(ErrorCode::IoError, "replace", false))
    });
    if baked.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    baked
}

/// 차수 = dtaVersion − 1(첫 보정서 002 — 실물 보정서 320/320).
fn amendment_order(xml: &str) -> u32 {
    xml.split_once("dtaVersion=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .and_then(|(value, _)| value.parse::<u32>().ok())
        .map_or(1, |value| value.saturating_sub(1).max(1))
}

/// 단락삭제(통특기 「단락삭제」 대화상자): 종류 하나 · 번호 여럿. 【청구항 N】은 내용까지 지운다.
#[tauri::command]
pub async fn editor_remove_items(
    window: Window,
    state: State<'_, EditorState>,
    kind: String,
    numbers: Vec<String>,
) -> Result<EditorViewDto, CoreError> {
    with_session(&state, &window, |session| {
        session.remove_items(&kind, &numbers)?;
        let title = title(session);
        Ok(view(session, title))
    })
}

/// 이 컴퓨터에 깔린 바탕체(`batang.ttc` · 1번 = BatangChe).
fn system_batang() -> Option<Vec<u8>> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let windows = cfg!(windows).then(|| {
        (
            folder("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
            folder("LOCALAPPDATA"),
        )
    });
    batang_places(folder("HOME"), windows)
        .into_iter()
        .find_map(|path| std::fs::read(path).ok())
}

/// 바탕체를 찾을 자리. 맥(`home`)은 Office 가 사용자 글꼴 폴더에 깔고, 윈도(`windows` = 윈도 폴더 · 사용자 앱 자료 폴더)는
/// 선택적 기능 「한국어 추가 글꼴」이 윈도 폴더에, 직접 깔면 사용자 폴더에 둔다. 윈도의 앱에는 `HOME` 이 없는 것이 보통이다.
fn batang_places(
    home: Option<PathBuf>,
    windows: Option<(PathBuf, Option<PathBuf>)>,
) -> Vec<PathBuf> {
    let mut places = Vec::new();
    if let Some(home) = home {
        places.push(home.join("Library/Fonts/batang.ttc"));
        places.push("/Library/Fonts/batang.ttc".into());
        places.push("/Applications/Microsoft Word.app/Contents/Resources/DFonts/batang.ttc".into());
    }
    if let Some((system, local)) = windows {
        places.push(system.join("Fonts").join("batang.ttc"));
        places.extend(local.map(|local| {
            local
                .join("Microsoft")
                .join("Windows")
                .join("Fonts")
                .join("batang.ttc")
        }));
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 바탕체 자리: 윈도 앱에는 `HOME` 이 없어도 윈도 글꼴 폴더 · 사용자 글꼴 폴더를 본다. 맥은 종전 세 곳.
    #[test]
    fn looks_for_batang_where_each_system_keeps_fonts() {
        let (system, local) = (PathBuf::from("W"), PathBuf::from("L"));
        assert_eq!(
            batang_places(None, Some((system.clone(), Some(local.clone())))),
            [
                system.join("Fonts/batang.ttc"),
                local.join("Microsoft/Windows/Fonts/batang.ttc")
            ]
        );
        let mac = batang_places(Some("/Users/a".into()), None);
        assert_eq!(mac.len(), 3);
        assert_eq!(mac[0], PathBuf::from("/Users/a/Library/Fonts/batang.ttc"));
        assert!(batang_places(None, None).is_empty());
    }

    #[test]
    fn comparison_table_titles() {
        assert_eq!(
            table_title("가", None, Some("x"), true),
            "보정 전후 대비표 — 가"
        );
        assert_eq!(
            table_title("가", Some("file"), Some("파일: 나.HLT"), false),
            "전후 대비표 — 가(기준: 파일: 나.HLT)"
        );
        assert_eq!(
            table_title("가", Some("original"), None, false),
            "전후 대비표 — 가(기준: 원출원)"
        );
        assert!(
            table_title("가", Some("file"), Some("나.docx"), true).ends_with("견주지 않았습니다.")
        );
    }

    #[test]
    fn bakes_over_a_file_the_save_dialog_agreed_to_replace() {
        let dir = std::env::temp_dir().join(format!("seoan-bake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("명세서.HLT");
        std::fs::write(&path, "옛").unwrap();
        // 지난번에 끊겨 남은 임시 파일이 있어도 굽는다.
        std::fs::write(dir.join("명세서.seoan-tmp.HLT"), "끊김").unwrap();
        // 코어처럼 있는 파일은 거절하는 굽기.
        let bake = |text: &'static str| {
            move |staged: &std::path::Path| {
                if staged.exists() {
                    return Err(CoreError::new(ErrorCode::OutputExists, "output", false));
                }
                std::fs::write(staged, text)
                    .map_err(|_| CoreError::new(ErrorCode::IoError, "write", false))
            }
        };
        bake_replacing(&path, bake("새")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "새");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "임시 파일이 남지 않는다"
        );
        // 굽다 실패하면 옛 파일이 남고 임시 파일은 치운다.
        let failed = bake_replacing(&path, |staged| {
            std::fs::write(staged, "반쯤").unwrap();
            Err(CoreError::new(
                ErrorCode::VerificationFailed,
                "verify",
                false,
            ))
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "새");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_tab_keeps_its_own_document_slot() {
        let state = EditorState::default();
        assert!(!Arc::ptr_eq(&state.slot("main"), &state.slot("doc-1")));
        assert!(Arc::ptr_eq(&state.slot("main"), &state.slot("main")));
        // 맡긴 파일이 있으면 「문서가 있다」로 본다(그 창에 또 열지 않고 새 탭으로).
        state.set_pending("doc-1", PathBuf::from("a.HLT"));
        assert!(state.has_document("doc-1") && !state.has_document("main"));
        state.forget("doc-1");
        assert!(!state.has_document("doc-1"));
    }

    /// 큰 문서를 굽느라 잠긴 탭이 있어도 창 목록 · 파일 찾기는 기다리지 않는다(메인 스레드가 기다리면 모든 창이 멈춘다).
    #[test]
    fn a_busy_document_does_not_block_the_window_list() {
        let dir = scratch("busy");
        let path = dir.join("큰 문서.HLT");
        hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
        let state = Arc::new(EditorState::default());
        let slot = state.slot("doc-10");
        {
            let mut slot = slot.lock().unwrap();
            slot.swap_session(Some(EditorSession::open(&path).unwrap()));
            slot.set_source(Some(path.clone()));
        }
        state.slot("doc-2"); // 문서 없는 창
        let look = |state: &Arc<EditorState>| {
            let (send, receive) = std::sync::mpsc::channel();
            let (state, path) = (state.clone(), path.clone());
            std::thread::spawn(move || {
                let _ = send.send((
                    state.open_windows(),
                    state.open_sources(),
                    state.has_document("doc-10"),
                    state.window_of(&path),
                ));
            });
            receive
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("잠긴 문서를 기다리지 않는다")
        };
        let busy = slot.lock().unwrap();
        assert_eq!(
            look(&state),
            (
                vec!["doc-10".to_string()],
                vec![path.clone()],
                true,
                Some("doc-10".to_string())
            )
        );
        drop(busy);
        // 겉은 문서와 함께 바뀐다: 문서를 닫으면 목록에서도 빠진다.
        {
            let mut slot = slot.lock().unwrap();
            slot.swap_session(None);
            slot.set_source(None);
        }
        assert_eq!(look(&state), (Vec::new(), Vec::new(), false, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 고치다 죽은 일(패닉)이 문서 잠금을 망가뜨려도 고친 문서로 친다 — 닫을 때 묻지 않고 버리지 않는다.
    #[test]
    fn a_document_whose_worker_crashed_is_still_unsaved() {
        let dir = scratch("poison");
        let path = dir.join("고치던 글.HLT");
        hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
        let state = EditorState::default();
        assert!(!state.is_dirty("main"));
        let slot = state.slot("main");
        let mut session = EditorSession::open(&path).unwrap();
        let body = session.paragraphs()[1].id.clone();
        session.replace_text(&body, "고친 글").unwrap();
        slot.lock().unwrap().swap_session(Some(session));
        assert!(state.is_dirty("main"));
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let _held = slot.lock().unwrap();
                std::panic::resume_unwind(Box::new("고치다 죽음"));
            });
            assert!(worker.join().is_err());
        });
        assert!(slot.is_poisoned());
        assert!(state.is_dirty("main"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// ⌘Q 뒤 「저장」이 실패하면 앱 끝내기를 멈춘다 — 안 멈추면 나중에 탭 하나를 닫을 때 모든 탭이 닫힌다.
    #[test]
    fn a_failed_save_while_closing_stops_quitting() {
        let state = EditorState::default();
        let quitting = |state: &EditorState| state.quitting.load(Ordering::SeqCst);
        state.quitting.store(true, Ordering::SeqCst);
        assert!(settle_close(&state, Ok(true)).unwrap());
        assert!(quitting(&state), "닫았으면 다음 탭으로 이어 간다");
        assert!(!settle_close(&state, Ok(false)).unwrap());
        assert!(!quitting(&state));
        state.quitting.store(true, Ordering::SeqCst);
        assert!(settle_close(&state, Err(refused("disk"))).is_err());
        assert!(!quitting(&state));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("seoan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 다른 이름으로 저장한 뒤의 ⌘S 는 새 파일로 간다(원본은 그대로) — 이어 쓰는 파일 · 바뀜 표지가 새 파일이다.
    #[test]
    fn saving_under_a_new_name_moves_the_tab_to_the_new_file() {
        let dir = scratch("save-as");
        let (original, copy) = (dir.join("출원본.HLT"), dir.join("수정본.HLT"));
        hlt_core::save_new_opinion_as_new(&original, hlt_core::WriteOptions::default()).unwrap();
        let before = std::fs::read(&original).unwrap();
        let mut slot = Slot::default();
        slot.swap_session(Some(EditorSession::open(&original).unwrap()));
        slot.set_source(Some(original.clone()));
        slot.stamp = stamp_of(&original);
        let edit_and_save = |slot: &mut Slot, text: &str, path: &std::path::Path| {
            let session = slot.session.as_mut().unwrap();
            let body = session.paragraphs()[1].id.clone();
            session.replace_text(&body, text).unwrap();
            session.save_over(path).unwrap();
            crate::source_pane::retarget(None, slot, path.to_path_buf()).unwrap();
        };
        edit_and_save(&mut slot, "첫 고침", &copy);
        assert_eq!(slot.source.as_deref(), Some(copy.as_path()));
        assert!(!changed_since(slot.stamp, &copy));
        // ⌘S 가 쓰는 자리는 `slot.source` 다.
        let next = slot.source.clone().unwrap();
        edit_and_save(&mut slot, "이어서 더 길게 고침", &next);
        assert!(
            !changed_since(slot.stamp, &copy),
            "같은 이름으로 다시 저장해도 표지를 새로 적는다"
        );
        assert_eq!(std::fs::read(&original).unwrap(), before);
        assert!(
            EditorSession::open(&copy)
                .unwrap()
                .paragraphs()
                .iter()
                .any(|paragraph| paragraph.text == "이어서 더 길게 고침")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 저장 창이 떠 있는 사이 이 탭에 다른 문서를 열었으면 쓰지 않는다 — 같은 문서를 고친 것은 그대로 저장한다.
    #[test]
    fn a_document_opened_while_asking_where_to_save_is_not_written() {
        let dir = scratch("asked");
        let path = dir.join("앞 문서.HLT");
        hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
        let mut session = EditorSession::open(&path).unwrap();
        let asked = Some(session.revision() >> 32);
        let body = session.paragraphs()[1].id.clone();
        session.replace_text(&body, "묻는 사이 고친 글").unwrap();
        session.undo().unwrap();
        assert!(still_open(&session, asked).is_ok());
        // 같은 파일을 다시 연 것도 다른 문서다(고친 것이 다르다).
        let other = EditorSession::open(&path).unwrap();
        let error = still_open(&other, asked).unwrap_err();
        assert_eq!(error.details["reason"], "document_changed");
        assert!(still_open(&other, None).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_dialogs_suggest_a_name_that_is_not_taken() {
        let dir = scratch("names");
        let source = dir.join("명세서 1.2.HLT");
        let suggest = |copy, mark, extension| {
            free_name(
                Some(&source),
                &source_stem(Some(&source), "편집본"),
                copy,
                mark,
                extension,
            )
        };
        // 최종본(.fin)만 있는 폴더처럼 그 이름이 비어 있으면 그대로 · 읽기 전용(원본 보호)이면 사본 이름.
        assert_eq!(suggest(false, "_사본", "HLT"), "명세서 1.2.HLT");
        assert_eq!(suggest(true, "_사본", "HLT"), "명세서 1.2_사본.HLT");
        assert_eq!(suggest(false, "_편집본", "docx"), "명세서 1.2.docx");
        // 있는 이름은 권하지 않는다: 원본 · 앞서 만든 사본 · HLT 를 만든 원고.
        for name in [
            "명세서 1.2.HLT",
            "명세서 1.2_사본.HLT",
            "명세서 1.2.docx",
            "명세서 1.2_편집본.docx",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert_eq!(suggest(false, "_사본", "HLT"), "명세서 1.2_사본 2.HLT");
        assert_eq!(suggest(true, "_사본", "HLT"), "명세서 1.2_사본 2.HLT");
        assert_eq!(
            suggest(false, "_편집본", "docx"),
            "명세서 1.2_편집본 2.docx"
        );
        // 사본에서 다시 만들면 번호만 올린다.
        for stem in ["명세서 1.2_사본", "명세서 1.2_사본 7"] {
            assert_eq!(
                free_name(Some(&source), stem, true, "_사본", "HLT"),
                "명세서 1.2_사본 2.HLT"
            );
        }
        // 파일이 없는 문서는 정한 이름.
        assert_eq!(
            free_name(None, &source_stem(None, "편집본"), false, "_사본", "HLT"),
            "편집본.HLT"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn suggested_names_drop_what_windows_refuses() {
        // 복구본 · 이전 판은 탭 이름에서 온다 — 윈도가 못 쓰는 쌍점을 뺀다.
        for (title, name) in [
            ("복구: 명세서.HLT", "복구 명세서.HLT"),
            (
                "이전 판: 명세서.HLT (2026-10-24 15:30:12)",
                "이전 판 명세서.HLT",
            ),
        ] {
            assert_eq!(file_name_from_title(&format!("{}.HLT", stem(title))), name);
        }
    }

    #[test]
    fn notices_a_file_changed_after_it_was_opened() {
        let dir = scratch("stamp");
        let path = dir.join("a.HLT");
        std::fs::write(&path, "열 때").unwrap();
        let stamp = stamp_of(&path);
        assert!(!changed_since(stamp, &path));
        // 다른 앱이 고쳤다(크기가 바뀐다 — 시각만 보면 같은 초 안의 고침을 놓칠 수 있다).
        std::fs::write(&path, "다른 앱이 고친 글").unwrap();
        assert!(changed_since(stamp, &path));
        // 표지가 없거나(새 문서) 파일이 없으면 묻지 않는다.
        assert!(!changed_since(None, &path));
        std::fs::remove_file(&path).unwrap();
        assert!(!changed_since(stamp, &path));
    }

    /// 여는 중인 창은 찬 창이다: 둘째 파일은 새 탭으로 가고, 같은 파일을 또 열면 그 창을 찾는다. 표는 어떻게 끝나든 지워진다.
    #[test]
    fn a_window_still_loading_a_file_is_not_empty() {
        let dir = scratch("opening");
        let (slow, other) = (dir.join("큰 문서.HLT"), dir.join("작은 문서.HLT"));
        std::fs::write(&slow, "a").unwrap();
        std::fs::write(&other, "b").unwrap();
        let state = EditorState::default();
        // Finder 가 맡긴 파일을 꺼내 읽기 시작했다.
        state.set_pending("main", slow.clone());
        let (path, opening) = state.begin_pending("main").unwrap();
        assert_eq!(path, slow);
        let opening = opening.expect("빈 창이다");
        assert!(state.has_document("main"));
        assert_eq!(state.window_of(&slow).as_deref(), Some("main"));
        assert!(state.begin("main", &other).is_none(), "둘째 파일은 새 탭");
        // 아직 문서는 없으니 닫을 때 저장을 묻지 않는다(「취소」한 빈 탭이 그냥 닫힌다).
        assert!(state.open_windows().is_empty());
        // 그 사이 이 창에 또 맡긴 파일은 꺼내되 여기서 열지 않는다.
        state.set_pending("main", other.clone());
        assert!(matches!(state.begin_pending("main"), Some((path, None)) if path == other));
        assert!(state.begin_pending("main").is_none());
        // 취소 · 오류: 표가 지워져 다시 빈 창이다.
        drop(opening);
        assert!(!state.has_document("main"));
        assert_eq!(state.window_of(&slow), None);
        // 창을 닫으면 표도 놓는다.
        let opening = state.begin("main", &slow).unwrap();
        state.forget("main");
        assert!(!state.has_document("main"));
        drop(opening);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 문서가 든 창에 맡긴 파일은 그 문서를 밀어내지 않는다.
    #[test]
    fn import_notes_go_once_to_the_tab_that_opens_the_document() {
        let state = EditorState::default();
        let note = hlt_core::ImportNote {
            kind: hlt_core::ImportNoteKind::Footnote,
            count: 2,
            place: String::new(),
            message: "각주 · 미주 2곳은 옮기지 않았습니다".into(),
        };
        let output = PathBuf::from("명세서.HLT");
        state.keep_import_notes(&output, vec![note.clone()]);
        assert!(
            state
                .take_import_notes(&PathBuf::from("다른.HLT"))
                .is_empty()
        );
        assert_eq!(state.take_import_notes(&output), [note.clone()]);
        assert!(state.take_import_notes(&output).is_empty());
        // 같은 자리에 다시 불러왔는데 알릴 것이 없으면 앞 알림도 없어진다.
        state.keep_import_notes(&output, vec![note]);
        state.keep_import_notes(&output, Vec::new());
        assert!(state.take_import_notes(&output).is_empty());
    }

    #[test]
    fn a_pending_file_does_not_replace_an_open_document() {
        let dir = scratch("pending");
        let path = dir.join("고치던 글.HLT");
        hlt_core::save_new_opinion_as_new(&path, hlt_core::WriteOptions::default()).unwrap();
        let state = EditorState::default();
        state
            .slot("main")
            .lock()
            .unwrap()
            .swap_session(Some(EditorSession::open(&path).unwrap()));
        state.set_pending("main", dir.join("다른.HLT"));
        assert!(matches!(state.begin_pending("main"), Some((_, None))));
        assert!(state.begin("main", &path).is_none());
        assert_eq!(state.open_windows(), ["main"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_the_tab_holding_the_same_file_by_any_spelling() {
        let dir = scratch("same");
        let (a, b) = (dir.join("a.HLT"), dir.join("b.HLT"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let other_spelling = dir.join("sub/../a.HLT");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        assert!(same_file(&a, &other_spelling));
        assert!(!same_file(&a, &b));

        let state = EditorState::default();
        state
            .slot("doc-2")
            .lock()
            .unwrap()
            .set_source(Some(a.clone()));
        state.set_pending("doc-3", b.clone());
        assert_eq!(state.window_of(&other_spelling).as_deref(), Some("doc-2"));
        assert_eq!(state.window_of(&b).as_deref(), Some("doc-3"));
        assert_eq!(state.window_of(&dir.join("c.HLT")), None);
    }
}

#[cfg(test)]
mod amendment_view_tests {
    use super::amendment_order;
    use hlt_core::amendment_items;

    /// 통특기 보정서(dta 의 XML 꼴) → 보정서 보기 항목 · 차수.
    #[test]
    fn reads_the_amendment_like_the_nkeditor_view() {
        let xml = "<KIPO keapsVersion=\"5.6\" dtaVersion=\"003\" editorKind=\"K\">\n<Amendment>\n\
            <AmendBody elementName=\"claim\" status=\"D\" attributeName=\"num\" attributeValue=\"3\">\n</AmendBody>\n\
            <AmendBody elementName=\"p\" status=\"A\" attributeName=\"num\" attributeValue=\"0012\">\n\
            <p num=\"0012\">새 글<br/>옛 <b>글</b></p>\n</AmendBody>\n</Amendment>\n</KIPO>";
        assert_eq!(amendment_order(xml), 2);
        let items = amendment_items(xml);
        assert_eq!(items.len(), 2);
        assert_eq!(
            (
                items[0].target.as_str(),
                items[0].method.as_str(),
                items[0].content.as_str()
            ),
            ("청구항 3", "삭제", "")
        );
        assert_eq!(
            (
                items[1].target.as_str(),
                items[1].method.as_str(),
                items[1].content.as_str()
            ),
            ("식별번호 [0012]", "정정", "새 글\n옛 글")
        );
    }
}

#[cfg(test)]
mod dropped_tests {
    #[test]
    fn dropped_paths_keep_the_picker_extension_filter() {
        assert!(super::dropped("/a/x.HLT".into(), &["hlt"]).is_ok());
        assert!(super::dropped("/a/x.exe".into(), &["hlt"]).is_err());
        assert!(super::dropped("/a/폴더".into(), &["hlt"]).is_err());
    }
}
