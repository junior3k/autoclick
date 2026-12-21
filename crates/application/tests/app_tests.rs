use autoclick_application::auto_service::{AutoStartArgs, start_auto};
use autoclick_application::button_service::{
    delete_button_rule, get_button_fields, get_buttons_overview, save_button_fields, save_stages,
    undo_buttons_edit,
};
use autoclick_application::game_service::{
    create_game, delete_game, detect_roblox_game, export_game_statistics_csv, get_game_statistics,
    list_all_games, roblox_clues, switch_game, update_game,
};
use autoclick_application::history_service::{clear_all, export_csv, get_history};
use autoclick_application::playback_service::{
    PlaybackStartArgs, play_editor_slice_sync, start_playback,
};
use autoclick_application::ports::{
    AppEvent, EventSink, HotkeyConflict, HotkeyPort, HttpPort, HttpResponse, InputPort,
    NotifierPort, OcrPort, PlatformPorts, ScreenCapturePort, SoundPort, SystemDiagnostics,
    SystemInfoPort, WindowInfo, WindowPort,
};
use autoclick_application::recording_service::{
    EditorOp, RecordStartArgs, apply_editor_op, compute_inverse_for_event, create_game_script,
    delete_game_script, duplicate_game_script, generate_rules_from_script, list_game_scripts,
    load_editor_view, recording_adjustments, rename_game_script, save_editor_events,
    start_recording,
};
use autoclick_application::routine_service::{
    get_routine_overview, save_active_routine, start_routine,
};
use autoclick_application::settings_service::{
    apply_hotkeys, get_config, get_diagnostics, list_windows, save_config_batch, test_sound,
};
use autoclick_application::state::AppContext;
use autoclick_application::tools_service::{
    calibrate_saturation, capture_reference_screen, load_active_templates,
    save_drag_target_from_point, test_ocr_on_reference, test_vision_on_reference,
};
use autoclick_application::update_service::{check_updates, install_update};
use autoclick_domain::games::GENERAL_SLUG;
use autoclick_domain::history::SessionRecord;
use autoclick_domain::hotkey::Combo;
use autoclick_domain::text::OcrWord;
use autoclick_domain::update::{ARTIFACT_KIND, UpdateOffer, package_signing_message};
use autoclick_domain::vision_types::{CaptureMode, CpuProfile, Region};
use autoclick_storage::history_store::{append_session, history_file_path, read_sessions};
use autoclick_vision::image_io::BgrImage;
use ed25519_dalek::{Signer, SigningKey};
use image::{ImageBuffer, Rgb, RgbImage};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<Self> {
        static CTR: AtomicU64 = AtomicU64::new(1);
        let id = CTR.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("autoclick_app_test_{}_{}", std::process::id(), id));
        std::fs::create_dir_all(&p)?;
        Ok(Self(p))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct FakeCapture {
    frame: Mutex<BgrImage>,
    rect: Region,
    last_mode: Mutex<Option<CaptureMode>>,
}

impl FakeCapture {
    fn solid(w: usize, h: usize, bgr_px: [u8; 3]) -> Self {
        let mut bgr = Vec::with_capacity(w * h * 3);
        for _ in 0..(w * h) {
            bgr.extend_from_slice(&bgr_px);
        }
        Self {
            frame: Mutex::new(BgrImage { w, h, bgr }),
            rect: (0, 0, w as i64, h as i64),
            last_mode: Mutex::new(None),
        }
    }

    fn set_frame(&self, img: BgrImage) {
        *self.frame.lock().unwrap() = img;
    }
}

impl ScreenCapturePort for FakeCapture {
    fn capture(
        &self,
        region: Option<Region>,
        mode: CaptureMode,
    ) -> Result<(BgrImage, (i64, i64)), String> {
        *self.last_mode.lock().unwrap() = Some(mode);
        let f = self.frame.lock().unwrap().clone();
        let origin = region.map_or((0, 0), |r| (r.0, r.1));
        Ok((f, origin))
    }

    fn virtual_screen_rect(&self) -> Region {
        self.rect
    }
}

#[derive(Default)]
struct FakeInput {
    clicks: Mutex<Vec<(i64, i64, bool, bool)>>,
    moves: Mutex<Vec<(i64, i64)>>,
    keys: Mutex<Vec<(i64, bool)>>,
    wheels: Mutex<Vec<i64>>,
    hook_started: Mutex<bool>,
    exact_clicks: Mutex<VecDeque<(bool, bool, i64, i64)>>,
    drained_wheels: Mutex<Vec<(i64, i64, i64)>>,
}

impl InputPort for FakeInput {
    fn cursor_pos(&self) -> (i64, i64) {
        (100, 120)
    }
    fn mouse_button_down(&self, _right: bool) -> bool {
        false
    }
    fn key_down(&self, _vk: i64) -> bool {
        false
    }
    fn pressed_keys(&self) -> Vec<i64> {
        vec![]
    }
    fn key_name(&self, vk: i64) -> String {
        if vk == 87 {
            "W".into()
        } else {
            format!("VK_{vk}")
        }
    }
    fn move_smooth(&self, x: i64, y: i64, _duration_sec: f64, _steps: i64) {
        self.moves.lock().unwrap().push((x, y));
    }
    fn mouse(&self, right: bool, down: bool) {
        let pos = *self.moves.lock().unwrap().last().unwrap_or(&(0, 0));
        self.clicks
            .lock()
            .unwrap()
            .push((pos.0, pos.1, right, down));
    }
    fn key(&self, vk: i64, down: bool) {
        self.keys.lock().unwrap().push((vk, down));
    }
    fn wheel(&self, steps: i64) {
        self.wheels.lock().unwrap().push(steps);
    }
    fn start_mouse_hook(&self) -> bool {
        *self.hook_started.lock().unwrap() = true;
        true
    }
    fn stop_mouse_hook(&self) {
        *self.hook_started.lock().unwrap() = false;
    }
    fn take_exact_click(&self, right: bool, down: bool) -> Option<(i64, i64)> {
        let mut q = self.exact_clicks.lock().unwrap();
        if let Some(pos) = q.iter().position(|(r, d, _, _)| *r == right && *d == down) {
            let item = q.remove(pos).unwrap();
            Some((item.2, item.3))
        } else {
            None
        }
    }
    fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
        std::mem::take(&mut *self.drained_wheels.lock().unwrap())
    }
}

struct FakeWindow {
    active_title: Mutex<Option<String>>,
    windows: Mutex<Vec<WindowInfo>>,
}

impl Default for FakeWindow {
    fn default() -> Self {
        Self {
            active_title: Mutex::new(Some("MeuJogo".into())),
            windows: Mutex::new(vec![WindowInfo {
                title: "MeuJogo".into(),
                exe: "meujogo.exe".into(),
                rect: (0, 0, 800, 600),
                ativa: true,
                valor_programa: "exe:meujogo.exe".into(),
            }]),
        }
    }
}

impl WindowPort for FakeWindow {
    fn list_windows(&self) -> Vec<WindowInfo> {
        self.windows.lock().unwrap().clone()
    }
    fn active_window_title(&self) -> Option<String> {
        self.active_title.lock().unwrap().clone()
    }
    fn window_title_at(&self, _x: i64, _y: i64) -> Option<String> {
        self.active_title.lock().unwrap().clone()
    }
    fn is_window_active(&self, target: &str) -> bool {
        self.active_title
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|t| t.to_lowercase().contains(&target.to_lowercase()))
    }
    fn find_window(&self, target: &str) -> bool {
        self.windows
            .lock()
            .unwrap()
            .iter()
            .any(|w| w.title.to_lowercase().contains(&target.to_lowercase()))
    }
    fn focus_window(&self, target: &str) -> bool {
        if self.find_window(target) {
            *self.active_title.lock().unwrap() = Some(target.to_string());
            true
        } else {
            false
        }
    }
    fn window_rect(&self, _target: Option<&str>) -> Option<Region> {
        Some((0, 0, 800, 600))
    }
}

#[derive(Default)]
struct FakeOcr {
    lines: Mutex<Vec<Vec<OcrWord>>>,
}

impl OcrPort for FakeOcr {
    fn read_lines(&self, _img: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
        Ok(self.lines.lock().unwrap().clone())
    }
}

#[derive(Default)]
struct FakeHttp {
    next_get: Mutex<Option<HttpResponse>>,
    posts: Mutex<Vec<(String, String)>>,
}

impl HttpPort for FakeHttp {
    fn get(&self, _url: &str) -> Result<HttpResponse, String> {
        self.next_get
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "no fake response".to_string())
    }
    fn post_json(&self, url: &str, body: &str) -> Result<HttpResponse, String> {
        self.posts
            .lock()
            .unwrap()
            .push((url.to_string(), body.to_string()));
        Ok(HttpResponse {
            status: 204,
            body: vec![],
        })
    }
}

#[derive(Default)]
struct FakeSound {
    played: Mutex<Vec<usize>>,
}

impl SoundPort for FakeSound {
    fn play_wav(&self, wav_bytes: &[u8]) {
        self.played.lock().unwrap().push(wav_bytes.len());
    }
}

#[derive(Default)]
struct FakeHotkeys {
    conflicts: Mutex<Vec<HotkeyConflict>>,
    registered: Mutex<Vec<(String, Combo)>>,
}

impl HotkeyPort for FakeHotkeys {
    fn register_hotkeys(&self, bindings: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
        *self.registered.lock().unwrap() = bindings;
        self.conflicts.lock().unwrap().clone()
    }
    fn unregister_all(&self) {}
}

#[derive(Default)]
struct FakeNotifier {
    messages: Mutex<Vec<(String, String)>>,
}

impl NotifierPort for FakeNotifier {
    fn notify(&self, title: &str, body: &str) {
        self.messages
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }
}

#[derive(Default)]
struct FakeSysInfo {
    installed: Mutex<Vec<String>>,
}

impl SystemInfoPort for FakeSysInfo {
    fn diagnostics(&self) -> SystemDiagnostics {
        SystemDiagnostics {
            windows_version: "Windows 11 24H2".into(),
            build_number: 26100,
            wgc_supported: true,
            webview2_version: Some("130.0.0.0".into()),
        }
    }
    fn install_update(
        &self,
        _exe_path: &Path,
        _new_bytes: &[u8],
        offer: &UpdateOffer,
    ) -> Result<(), String> {
        self.installed.lock().unwrap().push(offer.version.clone());
        Ok(())
    }
}

#[derive(Default)]
struct FakeEvents {
    events: Mutex<Vec<AppEvent>>,
}

impl EventSink for FakeEvents {
    fn emit(&self, event: AppEvent) {
        self.events.lock().unwrap().push(event);
    }
}

struct TestHarness {
    _dir: TempDir,
    ctx: Arc<AppContext>,
    capture: Arc<FakeCapture>,
    input: Arc<FakeInput>,
    ocr: Arc<FakeOcr>,
    http: Arc<FakeHttp>,
    sound: Arc<FakeSound>,
    hotkeys: Arc<FakeHotkeys>,
    sysinfo: Arc<FakeSysInfo>,
    events: Arc<FakeEvents>,
}

impl TestHarness {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let capture = Arc::new(FakeCapture::solid(200, 150, [20, 20, 20]));
        let input = Arc::new(FakeInput::default());
        let window = Arc::new(FakeWindow::default());
        let ocr = Arc::new(FakeOcr::default());
        let http = Arc::new(FakeHttp::default());
        let sound = Arc::new(FakeSound::default());
        let hotkeys = Arc::new(FakeHotkeys::default());
        let notifier = Arc::new(FakeNotifier::default());
        let sysinfo = Arc::new(FakeSysInfo::default());
        let events = Arc::new(FakeEvents::default());

        let ports = PlatformPorts {
            capture: capture.clone(),
            input: input.clone(),
            window,
            ocr: ocr.clone(),
            http: http.clone(),
            sound: sound.clone(),
            hotkeys: hotkeys.clone(),
            notifier,
            sysinfo: sysinfo.clone(),
        };
        let ctx = AppContext::new(
            dir.path().to_path_buf(),
            dir.path().join("autoclick.exe"),
            "0.43.0".into(),
            String::new(),
            "https://ac.cabro.me".into(),
            ports,
            events.clone(),
        );
        Self {
            _dir: dir,
            ctx: Arc::new(ctx),
            capture,
            input,
            ocr,
            http,
            sound,
            hotkeys,
            sysinfo,
            events,
        }
    }

    fn wait_until_idle(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.ctx.run.running.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for background run"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

fn write_textured_template(path: &Path, w: u32, h: u32) -> BgrImage {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    let mut rgb: RgbImage = ImageBuffer::new(w, h);
    let mut bgr = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 17 + y * 31) % 255) as u8;
            let g = ((x * 29 + y * 7) % 255) as u8;
            let b = ((x * 11 + y * 43) % 255) as u8;
            rgb.put_pixel(x, y, Rgb([r, g, b]));
            bgr.extend_from_slice(&[b, g, r]);
        }
    }
    rgb.save(path).unwrap();
    BgrImage {
        w: w as usize,
        h: h as usize,
        bgr,
    }
}

fn embed_template(
    scene_w: usize,
    scene_h: usize,
    tmpl: &BgrImage,
    ox: usize,
    oy: usize,
) -> BgrImage {
    let mut bgr = vec![15u8; scene_w * scene_h * 3];
    for y in 0..tmpl.h {
        for x in 0..tmpl.w {
            let si = ((oy + y) * scene_w + (ox + x)) * 3;
            let ti = (y * tmpl.w + x) * 3;
            bgr[si..si + 3].copy_from_slice(&tmpl.bgr[ti..ti + 3]);
        }
    }
    BgrImage {
        w: scene_w,
        h: scene_h,
        bgr,
    }
}

fn button_fields(img_name: &str, acao: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("acao".into(), acao.to_string());
    m.insert("imagem".into(), img_name.to_string());
    m.insert("confianca".into(), "0.7".to_string());
    m
}

#[test]
fn test_01_list_games_defaults_to_general() {
    let h = TestHarness::new();
    let list = list_all_games(&h.ctx);
    assert!(list.iter().any(|g| g.slug == GENERAL_SLUG));
}

#[test]
fn test_02_create_and_switch_game_batch_config() {
    let h = TestHarness::new();
    let g = create_game(&h.ctx, "Ragnarok", "123, 456").unwrap();
    assert_eq!(g.slug, "ragnarok");
    let mut opcoes = Map::new();
    opcoes.insert("intervalo".into(), json!(2.5));
    update_game(&h.ctx, "ragnarok", "Ragnarok", "123, 456", "", Some(opcoes)).unwrap();

    switch_game(&h.ctx, "ragnarok").unwrap();
    let cfg = get_config(&h.ctx);
    assert_eq!(cfg.get("jogo").and_then(Value::as_str), Some("ragnarok"));
    assert_eq!(cfg.get("intervalo").and_then(Value::as_f64), Some(2.5));
}

#[test]
fn test_03_delete_active_game_falls_back_to_general() {
    let h = TestHarness::new();
    create_game(&h.ctx, "Alpha", "").unwrap();
    switch_game(&h.ctx, "alpha").unwrap();
    assert!(delete_game(&h.ctx, "alpha").unwrap());
    assert_eq!(h.ctx.active_game_slug(), GENERAL_SLUG);
}

#[test]
fn test_04_cannot_delete_general_game() {
    let h = TestHarness::new();
    assert!(!delete_game(&h.ctx, GENERAL_SLUG).unwrap());
}

#[test]
fn test_05_settings_cpu_profile_live_update_and_capture_mode() {
    let h = TestHarness::new();
    assert_eq!(h.ctx.cpu_profile(), CpuProfile::Normal);
    assert_eq!(h.ctx.capture_mode(), CaptureMode::Auto);

    let res = save_config_batch(
        &h.ctx,
        vec![
            ("perfil_cpu".into(), json!("leve")),
            ("captura_modo".into(), json!("gdi")),
        ],
    )
    .unwrap();
    assert!(res.changed);
    assert_eq!(h.ctx.cpu_profile(), CpuProfile::Leve);
    assert_eq!(h.ctx.capture_mode(), CaptureMode::Gdi);
    assert_eq!(h.ctx.vision_pool.profile(), CpuProfile::Leve);
}

#[test]
fn test_06_hotkey_conflicts_emitted_on_apply() {
    let h = TestHarness::new();
    *h.hotkeys.conflicts.lock().unwrap() = vec![HotkeyConflict {
        action: "parar".into(),
        hotkey: "F8".into(),
        reason: "já em uso".into(),
    }];
    let conflicts = apply_hotkeys(&h.ctx);
    assert_eq!(conflicts.len(), 1);
    let emitted = h.events.events.lock().unwrap();
    assert!(
        emitted
            .iter()
            .any(|e| matches!(e, AppEvent::HotkeyConflicts { conflicts } if conflicts.len() == 1))
    );
}

#[test]
fn test_07_save_config_batch_re_registers_hotkeys_when_hotkey_changes() {
    let h = TestHarness::new();
    save_config_batch(&h.ctx, vec![("atalho_parar".into(), json!("F9"))]).unwrap();
    let reg = h.hotkeys.registered.lock().unwrap();
    assert!(!reg.is_empty());
}

#[test]
fn test_08_run_control_toggle_pause_and_single_run_guard() {
    let h = TestHarness::new();
    assert!(!h.ctx.run.toggle_pause());
    h.ctx.run.try_start("auto").unwrap();
    assert!(h.ctx.run.try_start("rotina").is_err());
    assert!(h.ctx.run.toggle_pause());
    assert!(!h.ctx.run.toggle_pause());
    h.ctx.run.finish();
}

#[test]
fn test_09_buttons_crud_and_per_game_undo_isolation() {
    let h = TestHarness::new();
    create_game(&h.ctx, "GameA", "").unwrap();
    create_game(&h.ctx, "GameB", "").unwrap();

    switch_game(&h.ctx, "gamea").unwrap();
    let errs = save_button_fields(&h.ctx, "Play", &button_fields("play.png", "clicar")).unwrap();
    assert!(errs.is_empty());
    let ov = get_buttons_overview(&h.ctx);
    assert_eq!(ov.botoes.len(), 1);
    assert!(ov.pode_desfazer);

    // GameB must NOT see GameA's undo stack
    switch_game(&h.ctx, "gameb").unwrap();
    let ov_b = get_buttons_overview(&h.ctx);
    assert!(!ov_b.pode_desfazer);

    // Switch back to GameA and undo
    switch_game(&h.ctx, "gamea").unwrap();
    assert!(undo_buttons_edit(&h.ctx).unwrap());
    assert_eq!(get_buttons_overview(&h.ctx).botoes.len(), 0);
}

#[test]
fn test_10_buttons_get_fields_save_stages_and_delete() {
    let h = TestHarness::new();
    save_button_fields(&h.ctx, "Ok", &button_fields("ok.png", "clicar")).unwrap();
    let f = get_button_fields(&h.ctx, "Ok");
    assert!(!f.is_empty());

    let mut stage = BTreeMap::new();
    stage.insert("etapa".into(), "Lobby".to_string());
    stage.insert("quando".into(), "Ok".to_string());
    let errs = save_stages(&h.ctx, &[stage]).unwrap();
    assert!(errs.is_empty());
    assert_eq!(get_buttons_overview(&h.ctx).etapas.len(), 1);

    delete_button_rule(&h.ctx, "Ok").unwrap();
    assert_eq!(get_buttons_overview(&h.ctx).botoes.len(), 0);
}

#[test]
fn test_11_scripts_crud_in_active_game() {
    let h = TestHarness::new();
    let name = create_game_script(&h.ctx, "Farm").unwrap();
    assert_eq!(name, "Farm");
    let dup = duplicate_game_script(&h.ctx, "Farm").unwrap().unwrap();
    rename_game_script(&h.ctx, &dup, "Boss").unwrap();
    let list = list_game_scripts(&h.ctx);
    assert!(list.iter().any(|s| s.nome == "Farm"));
    assert!(list.iter().any(|s| s.nome == "Boss"));
    assert!(delete_game_script(&h.ctx, "Boss").unwrap());
}

#[test]
fn test_12_editor_load_ops_save_and_inverse() {
    let h = TestHarness::new();
    create_game_script(&h.ctx, "s1").unwrap();
    let evs = vec![
        json!({"t": 0.5, "tipo": "clique", "x": 10, "y": 20}),
        json!({"t": 5.0, "tipo": "clique", "x": 30, "y": 40}),
    ];
    save_editor_events(&h.ctx, "s1", &evs, Some(0.2)).unwrap();
    let view = load_editor_view(&h.ctx, "s1").unwrap();
    assert_eq!(
        view.get("linhas").and_then(Value::as_array).map(Vec::len),
        Some(2)
    );

    let v2 = apply_editor_op(
        &h.ctx,
        &evs,
        EditorOp::ShortenWaits {
            above: 2.0,
            to: 1.0,
        },
    )
    .unwrap();
    assert_eq!(
        v2.get("linhas").and_then(Value::as_array).map(Vec::len),
        Some(2)
    );

    let (inv_evs, _msg) = compute_inverse_for_event(
        &h.ctx,
        &[
            json!({"tipo": "tecla", "tecla": "W", "vk": 87, "estado": "baixo", "t": 0.1}),
            json!({"tipo": "tecla", "tecla": "W", "vk": 87, "estado": "cima", "t": 0.6}),
        ],
        1,
    )
    .unwrap();
    assert_eq!(inv_evs.len(), 2);
}

#[test]
fn test_13_recording_adjustments_uses_game_dir_and_nome_parar() {
    let h = TestHarness::new();
    create_game(&h.ctx, "Zelda", "").unwrap();
    switch_game(&h.ctx, "zelda").unwrap();
    let adj = recording_adjustments(&h.ctx);
    let pasta = adj.get("pasta").and_then(Value::as_str).unwrap_or("");
    assert!(pasta.contains("zelda"));
    assert!(adj.get("nome_parar").and_then(Value::as_str).is_some());
}

#[test]
fn test_14_recording_passive_session_writes_history_and_script() {
    let h = TestHarness::new();
    h.input
        .exact_clicks
        .lock()
        .unwrap()
        .push_back((false, true, 50, 60));
    h.input
        .exact_clicks
        .lock()
        .unwrap()
        .push_back((false, false, 50, 60));
    start_recording(
        &h.ctx,
        RecordStartArgs {
            script: Some("rec_test".into()),
            duracao: Some(0.05),
            atraso: Some(0.0),
            janela: None,
            teclado: Some(false),
            roda: Some(false),
        },
    )
    .unwrap();
    h.wait_until_idle();
    assert!(
        list_game_scripts(&h.ctx)
            .iter()
            .any(|s| s.nome == "rec_test")
    );
    let hist = get_history(&h.ctx, 10);
    assert_eq!(hist.sessoes.len(), 1);
}

#[test]
fn test_15_playback_runs_and_executes_wait_marker_with_vision() {
    let h = TestHarness::new();
    let tmpl_path = h.ctx.game_dir(GENERAL_SLUG).join("botoes").join("alvo.png");
    let tmpl = write_textured_template(&tmpl_path, 24, 24);
    h.capture.set_frame(embed_template(200, 150, &tmpl, 40, 50));

    create_game_script(&h.ctx, "play1").unwrap();
    save_editor_events(
        &h.ctx,
        "play1",
        &[
            json!({
                "t": 0.05,
                "tipo": "aguardar_marcador",
                "botao": "alvo.png",
                "timeout": 2.0,
                "ate": "aparecer",
                "ao_estourar": "continuar"
            }),
            json!({"t": 0.1, "tipo": "clique", "x": 100, "y": 100}),
        ],
        Some(0.0),
    )
    .unwrap();

    start_playback(
        &h.ctx,
        PlaybackStartArgs {
            script: Some("play1".into()),
            velocidade: Some(2.0),
            atraso: Some(0.0),
            loop_count: Some(1),
            pausa_loop: Some(0.0),
            janela: None,
            checar_janela: Some(false),
            teclas: Some(false),
            auto_detect: Some(false),
        },
    )
    .unwrap();
    h.wait_until_idle();
    assert!(!h.input.clicks.lock().unwrap().is_empty());
    let hist = read_sessions(&history_file_path(&h.ctx.base_dir));
    assert_eq!(hist.len(), 1);
}

#[test]
fn test_16_playback_auto_detect_clicks_detected_button() {
    let h = TestHarness::new();
    let tmpl_path = h
        .ctx
        .game_dir(GENERAL_SLUG)
        .join("botoes")
        .join("jogar.png");
    let tmpl = write_textured_template(&tmpl_path, 24, 24);
    let mut fields = button_fields("jogar.png", "clicar");
    fields.insert("auto_detect".into(), "sim".into());
    save_button_fields(&h.ctx, "jogar", &fields).unwrap();

    h.capture.set_frame(embed_template(200, 150, &tmpl, 60, 40));

    create_game_script(&h.ctx, "p_auto").unwrap();
    save_editor_events(
        &h.ctx,
        "p_auto",
        &[json!({"t": 0.02, "tipo": "clique", "x": 10, "y": 10})],
        Some(0.0),
    )
    .unwrap();

    let ctx_stop = h.ctx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        ctx_stop.run.request_stop();
    });

    start_playback(
        &h.ctx,
        PlaybackStartArgs {
            script: Some("p_auto".into()),
            velocidade: Some(2.0),
            atraso: Some(0.0),
            loop_count: Some(1),
            pausa_loop: Some(0.0),
            janela: None,
            checar_janela: Some(false),
            teclas: Some(false),
            auto_detect: Some(true),
        },
    )
    .unwrap();
    h.wait_until_idle();
    let moves = h.input.moves.lock().unwrap();
    assert!(
        moves
            .iter()
            .any(|(x, y)| (*x - 72).abs() <= 2 && (*y - 52).abs() <= 2)
    );
}

#[test]
fn test_17_play_editor_slice_sync_executes_subset() {
    let h = TestHarness::new();
    let evs = vec![
        json!({"t": 0.01, "tipo": "clique", "x": 15, "y": 25}),
        json!({"t": 0.02, "tipo": "clique", "x": 35, "y": 45}),
    ];
    play_editor_slice_sync(h.ctx.clone(), &evs, 0, 1).unwrap();
    assert!(!h.input.moves.lock().unwrap().is_empty());
}

#[test]
fn test_18_routine_save_and_execution_with_vision_wait_button() {
    let h = TestHarness::new();
    let tmpl_path = h
        .ctx
        .game_dir(GENERAL_SLUG)
        .join("botoes")
        .join("pronto.png");
    let tmpl = write_textured_template(&tmpl_path, 24, 24);
    save_button_fields(&h.ctx, "Pronto", &button_fields("pronto.png", "clicar")).unwrap();
    h.capture.set_frame(embed_template(200, 150, &tmpl, 30, 30));

    create_game_script(&h.ctx, "r1").unwrap();
    save_editor_events(
        &h.ctx,
        "r1",
        &[json!({"t": 0.02, "tipo": "clique", "x": 20, "y": 20})],
        Some(0.0),
    )
    .unwrap();

    let mut rot = autoclick_domain::routine::default_routine();
    rot.insert(
        "itens".into(),
        json!([
            {"tipo": "esperar_botao", "botao": "pronto", "timeout": 2.0, "clicar": true},
            {"tipo": "script", "script": "r1"}
        ]),
    );
    rot.insert("voltas".into(), json!(1));
    let ov = save_active_routine(&h.ctx, &rot).unwrap();
    assert!(ov.problemas.is_empty());

    save_config_batch(
        &h.ctx,
        vec![
            ("janela".into(), json!("MeuJogo")),
            ("atraso".into(), json!(0.0)),
        ],
    )
    .unwrap();
    start_routine(&h.ctx).unwrap();
    h.wait_until_idle();
    assert!(!h.input.clicks.lock().unwrap().is_empty());
}

#[test]
fn test_19_auto_mode_relative_log_and_real_session_telemetry() {
    let h = TestHarness::new();
    let tmpl_path = h.ctx.game_dir(GENERAL_SLUG).join("botoes").join("b1.png");
    let tmpl = write_textured_template(&tmpl_path, 24, 24);
    save_button_fields(&h.ctx, "B1", &button_fields("b1.png", "clicar")).unwrap();
    h.capture.set_frame(embed_template(200, 150, &tmpl, 50, 50));

    save_config_batch(&h.ctx, vec![("log".into(), json!("logs/auto.csv"))]).unwrap();

    start_auto(
        &h.ctx,
        AutoStartArgs {
            janela: None,
            modo: Some("imagem".into()),
            palavras: None,
            intervalo: Some(0.05),
            cooldown: Some(0.0),
            max_cliques: Some(1),
            duracao: Some(2.0),
            variacao: Some(0.0),
            confianca: Some(0.7),
        },
    )
    .unwrap();
    h.wait_until_idle();

    let log_file = h.ctx.base_dir.join("logs/auto.csv");
    assert!(log_file.is_file());
    let hist = read_sessions(&history_file_path(&h.ctx.base_dir));
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].get("total_acoes").and_then(Value::as_i64), Some(1));
}

#[test]
fn test_20_tools_loads_game_then_general_and_previews() {
    let h = TestHarness::new();
    create_game(&h.ctx, "Chess", "").unwrap();
    switch_game(&h.ctx, "chess").unwrap();

    let game_png = h.ctx.game_dir("chess").join("botoes").join("king.png");
    write_textured_template(&game_png, 20, 20);
    let gen_png = h.ctx.game_dir(GENERAL_SLUG).join("botoes").join("ok.png");
    write_textured_template(&gen_png, 20, 20);

    let tpls = load_active_templates(&h.ctx);
    assert_eq!(tpls.len(), 2);

    let url = capture_reference_screen(&h.ctx, None).unwrap();
    assert!(url.starts_with("http://preview.localhost/") || url.starts_with("preview://"));
    assert!(h.ctx.last_preview_bgra.lock().unwrap().is_some());

    h.ocr.lines.lock().unwrap().push(vec![OcrWord {
        text: "play".into(),
        x: 10,
        y: 10,
        w: 30,
        h: 12,
    }]);
    let hits = test_ocr_on_reference(&h.ctx, "Play").unwrap();
    assert_eq!(hits.len(), 1);
}

#[test]
fn test_21_tools_vision_saturation_and_drag_target() {
    let h = TestHarness::new();
    let tmpl_path = h.ctx.game_dir(GENERAL_SLUG).join("botoes").join("btn.png");
    let tmpl = write_textured_template(&tmpl_path, 24, 24);
    h.capture.set_frame(embed_template(200, 150, &tmpl, 45, 55));
    capture_reference_screen(&h.ctx, None).unwrap();

    let hits = test_vision_on_reference(&h.ctx, 0.7).unwrap();
    assert!(!hits.is_empty());

    let (limit, _) = calibrate_saturation(80.0, 20.0, Some(75.0), Some((&h.ctx, "Btn"))).unwrap();
    assert!(limit.is_some());

    let tgt = save_drag_target_from_point(&h.ctx, "Btn", (150, 120), (10, 10)).unwrap();
    assert!(tgt.is_object() || tgt.is_array());
}

#[test]
fn test_22_history_export_clear_and_game_stats_csv() {
    let h = TestHarness::new();
    append_session(
        &history_file_path(&h.ctx.base_dir),
        &SessionRecord {
            modo: "automatico".into(),
            motivo: "fim".into(),
            jogo: GENERAL_SLUG.into(),
            segundos: 12.5,
            pausado_seg: 0.0,
            acoes: 3,
            partidas: 1,
            cliques: BTreeMap::default(),
            arrastos: BTreeMap::default(),
            falhas: BTreeMap::default(),
        },
    )
    .unwrap();

    assert!(!get_game_statistics(&h.ctx).is_empty());
    let stats_csv = h.ctx.base_dir.join("stats.csv");
    export_game_statistics_csv(&h.ctx, &stats_csv).unwrap();
    assert!(stats_csv.is_file());

    let hist_csv = h.ctx.base_dir.join("hist.csv");
    assert_eq!(export_csv(&h.ctx, &hist_csv).unwrap(), 1);
    assert!(hist_csv.is_file());

    clear_all(&h.ctx).unwrap();
    assert_eq!(get_history(&h.ctx, 10).sessoes.len(), 0);
}

#[test]
fn test_23_sound_diagnostics_windows_and_roblox_clues() {
    let h = TestHarness::new();
    test_sound(&h.ctx, "clique");
    assert!(!h.sound.played.lock().unwrap().is_empty());
    assert_eq!(get_diagnostics(&h.ctx).build_number, 26100);
    assert_eq!(list_windows(&h.ctx).len(), 1);
    let det = detect_roblox_game(&h.ctx, Some(h.ctx.base_dir.as_path()));
    assert!(det.slug.is_none());
    let _clues = roblox_clues(Some(h.ctx.base_dir.as_path()));
}

#[test]
fn test_24_generate_rules_from_script_and_check_routine_overview() {
    let h = TestHarness::new();
    create_game_script(&h.ctx, "g1").unwrap();
    save_editor_events(
        &h.ctx,
        "g1",
        &[json!({"t": 0.1, "tipo": "clique", "x": 10, "y": 10})],
        Some(0.0),
    )
    .unwrap();
    let _summary = generate_rules_from_script(&h.ctx, "g1", false).unwrap();
    let ov = get_routine_overview(&h.ctx);
    assert!(!ov.problemas.is_empty()); // empty routine reports validation message
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[test]
fn test_25_update_signature_verification_and_install() {
    let h = TestHarness::new();
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let pk_hex = to_hex(&sk.verifying_key().to_bytes());

    let payload = b"FAKE_EXE_BYTES";
    let mut hasher = Sha256::new();
    hasher.update(payload);
    let sha_hex = to_hex(&hasher.finalize());

    let msg = package_signing_message("0.44.0", ARTIFACT_KIND, &sha_hex, payload.len() as u64);
    let sig = sk.sign(&msg);
    let sig_hex = to_hex(&sig.to_bytes());

    let ctx_signed = AppContext::new(
        h.ctx.base_dir.clone(),
        h.ctx.exe_path.clone(),
        "0.43.0".into(),
        pk_hex,
        "https://ac.cabro.me".into(),
        PlatformPorts {
            capture: h.capture.clone(),
            input: h.input.clone(),
            window: Arc::new(FakeWindow::default()),
            ocr: h.ocr.clone(),
            http: h.http.clone(),
            sound: h.sound.clone(),
            hotkeys: h.hotkeys.clone(),
            notifier: Arc::new(FakeNotifier::default()),
            sysinfo: h.sysinfo.clone(),
        },
        h.events.clone(),
    );

    let manifest_json = json!({
        "mensagem": "Nova versão disponível",
        "atualizacoes": {
            ARTIFACT_KIND: {
                "versao": "0.44.0",
                "artefato": ARTIFACT_KIND,
                "sha256": sha_hex,
                "tamanho": payload.len(),
                "assinatura": sig_hex,
                "url": "https://ac.cabro.me/autoclick.exe",
                "notas": "Melhorias"
            }
        }
    });
    *h.http.next_get.lock().unwrap() = Some(HttpResponse {
        status: 200,
        body: manifest_json.to_string().into_bytes(),
    });
    let dto = check_updates(&ctx_signed).unwrap();
    assert!(dto.has_update);
    assert_eq!(dto.version, "0.44.0");

    *h.http.next_get.lock().unwrap() = Some(HttpResponse {
        status: 200,
        body: payload.to_vec(),
    });
    install_update(&ctx_signed, &dto).unwrap();
    assert_eq!(h.sysinfo.installed.lock().unwrap().as_slice(), &["0.44.0"]);
}

#[test]
fn test_26_update_rejects_bad_signature() {
    let h = TestHarness::new();
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let pk_hex = to_hex(&sk.verifying_key().to_bytes());
    let ctx_signed = AppContext::new(
        h.ctx.base_dir.clone(),
        h.ctx.exe_path.clone(),
        "0.43.0".into(),
        pk_hex,
        "https://ac.cabro.me".into(),
        PlatformPorts {
            capture: h.capture.clone(),
            input: h.input.clone(),
            window: Arc::new(FakeWindow::default()),
            ocr: h.ocr.clone(),
            http: h.http.clone(),
            sound: h.sound.clone(),
            hotkeys: h.hotkeys.clone(),
            notifier: Arc::new(FakeNotifier::default()),
            sysinfo: h.sysinfo.clone(),
        },
        h.events.clone(),
    );
    let manifest_json = json!({
        "atualizacoes": {
            ARTIFACT_KIND: {
                "versao": "0.44.0",
                "artefato": ARTIFACT_KIND,
                "sha256": "0".repeat(64),
                "tamanho": 14,
                "assinatura": "0".repeat(128),
                "url": "https://ac.cabro.me/autoclick.exe"
            }
        }
    });
    *h.http.next_get.lock().unwrap() = Some(HttpResponse {
        status: 200,
        body: manifest_json.to_string().into_bytes(),
    });
    assert!(check_updates(&Arc::new(ctx_signed)).is_err());
}

#[test]
fn test_27_save_config_batch_reports_unchanged() {
    let h = TestHarness::new();
    save_config_batch(&h.ctx, vec![("atraso".into(), json!(4.0))]).unwrap();
    let res = save_config_batch(&h.ctx, vec![("atraso".into(), json!(4.0))]).unwrap();
    assert!(!res.changed);
}

#[test]
fn test_28_analyze_and_save_crop_creates_button_png() {
    let h = TestHarness::new();
    let tmpl = write_textured_template(&h.ctx.base_dir.join("tmp_src.png"), 20, 20);
    h.capture.set_frame(embed_template(100, 100, &tmpl, 10, 10));
    capture_reference_screen(&h.ctx, None).unwrap();
    let res = autoclick_application::tools_service::analyze_and_save_crop(
        &h.ctx,
        (10, 10, 20, 20),
        Some("novo_btn"),
    )
    .unwrap();
    assert!(res.saved_path.is_some());
    assert!(
        h.ctx
            .game_dir(GENERAL_SLUG)
            .join("botoes/novo_btn.png")
            .is_file()
    );
}

#[test]
fn test_29_import_game_script_works() {
    let h = TestHarness::new();
    let ext = h.ctx.base_dir.join("external_script.json");
    std::fs::write(
        &ext,
        r#"{"versao":2,"cauda":0.0,"eventos":[{"t":0.1,"tipo":"clique","x":10,"y":10}]}"#,
    )
    .unwrap();
    let name = autoclick_application::recording_service::import_game_script(&h.ctx, &ext).unwrap();
    assert_eq!(name, "external_script");
    assert!(
        list_game_scripts(&h.ctx)
            .iter()
            .any(|s| s.nome == "external_script")
    );
}

#[test]
fn test_30_editor_ops_delete_duplicate_shift_insert_edit() {
    let h = TestHarness::new();
    let evs = vec![
        json!({"t": 1.0, "tipo": "clique", "x": 10, "y": 10}),
        json!({"t": 2.0, "tipo": "clique", "x": 20, "y": 20}),
    ];
    let v_dup = apply_editor_op(&h.ctx, &evs, EditorOp::Duplicate { indices: vec![0] }).unwrap();
    assert_eq!(
        v_dup.get("linhas").and_then(Value::as_array).map(Vec::len),
        Some(3)
    );
    let v_del = apply_editor_op(&h.ctx, &evs, EditorOp::Delete { indices: vec![1] }).unwrap();
    assert_eq!(
        v_del.get("linhas").and_then(Value::as_array).map(Vec::len),
        Some(1)
    );
    let v_shift = apply_editor_op(
        &h.ctx,
        &evs,
        EditorOp::Shift {
            index: 1,
            delta: 0.5,
        },
    )
    .unwrap();
    assert_eq!(
        v_shift
            .get("linhas")
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(2)
    );
}

#[test]
fn test_31_detect_roblox_game_matches_log_id() {
    let h = TestHarness::new();
    create_game(&h.ctx, "BloxFruits", "2753915549").unwrap();
    let log_dir = h.ctx.base_dir.join("roblox_logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    std::fs::write(
        log_dir.join("0.400_log.log"),
        "2026-01-01T00:00:00Z Joining game 'abc' place 2753915549 at 127.0.0.1\n",
    )
    .unwrap();
    let det = detect_roblox_game(&h.ctx, Some(&log_dir));
    assert_eq!(det.slug.as_deref(), Some("bloxfruits"));
    assert_eq!(det.detected_id, "2753915549");
}

#[test]
fn test_32_switch_game_missing_returns_error() {
    let h = TestHarness::new();
    assert!(switch_game(&h.ctx, "nao_existe").is_err());
}

#[test]
fn test_33_create_game_empty_name_returns_error() {
    let h = TestHarness::new();
    assert!(create_game(&h.ctx, "   ", "").is_err());
}

#[test]
fn test_34_test_vision_without_capture_returns_error() {
    let h = TestHarness::new();
    assert!(test_vision_on_reference(&h.ctx, 0.8).is_err());
}

#[test]
fn test_35_test_ocr_without_capture_returns_error() {
    let h = TestHarness::new();
    assert!(test_ocr_on_reference(&h.ctx, "Ok").is_err());
}
