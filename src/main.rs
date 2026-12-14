use eframe::egui;
use sqlx::{Row, SqlitePool, sqlite::SqlitePoolOptions};
use std::{fs, path::Path, time::SystemTime};
use walkdir::WalkDir;

struct FileInfo {
    rel_path: String,
    modified: SystemTime,
    size: u64,
}

fn list_files(root: &Path) -> Vec<FileInfo> {
    let mut out = Vec::new();
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        let rel = entry.path().strip_prefix(root).unwrap();
        out.push(FileInfo {
            rel_path: rel.to_string_lossy().replace('\\', "/"),
            modified,
            size: meta.len(),
        });
    }
    out
}

fn sync(dir1: &Path, dir2: &Path, dry_run: bool) -> Result<Vec<String>, String> {
    check_dir(dir1)?;
    check_dir(dir2)?;
    let mut log = Vec::new();
    for f in list_files(dir1) {
        let p1 = dir1.join(&f.rel_path);
        let p2 = dir2.join(&f.rel_path);
        let Ok(m2) = fs::metadata(&p2).and_then(|m| m.modified()) else {
            continue;
        };
        if m2 > f.modified {
            if dry_run {
                log.push(format!("[тест] було б видалено: {}", f.rel_path));
            } else {
                match fs::remove_file(&p1) {
                    Ok(_) => log.push(format!("видалено: {}", f.rel_path)),
                    Err(e) => log.push(format!("помилка {}: {e}", f.rel_path)),
                }
            }
        }
    }
    if log.is_empty() {
        log.push("нічого робити".to_string());
    }
    Ok(log)
}

fn search(dir: &Path, ext: &str, min_kib: u64) -> Result<Vec<FileInfo>, String> {
    check_dir(dir)?;
    let ext = ext.trim().trim_start_matches('.').to_lowercase();
    let any = ext.is_empty() || ext == "*";
    Ok(list_files(dir)
        .into_iter()
        .filter(|f| {
            let ext_ok = any || f.rel_path.to_lowercase().ends_with(&format!(".{ext}"));
            ext_ok && f.size > min_kib * 1024
        })
        .collect())
}


fn check_dir(p: &Path) -> Result<(), String> {
    if !p.exists() {
        Err(format!("папку \"{}\" не знайдено", p.display()))
    } else if !p.is_dir() {
        Err(format!("\"{}\" — це не папка", p.display()))
    } else if fs::read_dir(p).is_err() {
        Err(format!("немає доступу до папки \"{}\"", p.display()))
    } else {
        Ok(())
    }
}

fn parse_kib(s: &str) -> Result<u64, String> {
    s.trim()
        .parse::<u64>()
        .map_err(|_| format!("kib має бути невід'ємним цілим числом, а не \"{}\"", s.trim()))
}

fn utility_name() -> String {
    std::env::args()
        .next()
        .and_then(|a| Path::new(&a).file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "<program_name>".into())
}

fn help_text() -> String {
    let n = utility_name();
    format!(
        "\
        Опис: {n} — утиліта для пошуку файлів за розширенням і розміром та синхронізації двох папок.
        Без аргументів запускає графічний інтерфейс (синхронізація, пошук, історія в SQLite).

        Використання:
        {n} find_stats DIR EXT KB
        {n} sync DIR1 DIR2
        {n} -h | --help

        Команди та параметри:
        find_stats   Рекурсивний пошук файлів у папці DIR (виводить шлях і дату зміни)
            DIR        Шлях до папки для пошуку (наприклад, /home/user/docs або C:\\docs)
            EXT        Розширення без крапки (наприклад, txt) або \"*\" для будь-яких файлів
            KB         Мінімальний розмір у кілобайтах (ціле число >= 0; виводяться файли > KB)

        sync         Синхронізація DIR1 відносно DIR2 (видаляє з DIR1 застарілі версії файлів)
            DIR1       Цільова папка, у якій видаляються старіші дублікати
            DIR2       Еталонна папка, з якою порівнюється дата модифікації файлів

        -h, --help   Показати цю довідку")
}

fn fail(msg: &str, err_code: i32) -> ! {
    eprintln!("Error: {msg}\n{}", help_text());
    std::process::exit(err_code);
}


fn run_cli(args: &[String]) {
    if !(3..=4).contains(&args.len()) {
        fail(&format!("очікується 3-4 аргументи (DIRR EXT kib), отримано {}", args.len()), 2);
    }

    match args {
        [cmd] if cmd == "find_stats" => {
            println!("Тільки команда без аргументів");
        }
        [cmd, dir, dir_diff] if cmd == "sync" => {
            if let Ok(d) = sync(Path::new(dir), Path::new(dir_diff), false) {
                if let Ok(rt) = tokio::runtime::Runtime::new() {
                    if let Ok(pool) = rt.block_on(db_connect()) {
                        let d = format!("{}", d.join("; "));
                        rt.block_on(db_save(&pool, "sync", &d));
                    }
                }
            }
        }
        [cmd, dir, ext, kib] if cmd == "find_stats" => {
            let kib = parse_kib(kib).unwrap_or_else(|e| fail(&e, 2));
            let found = search(Path::new(dir), ext, kib).unwrap_or_else(|e| fail(&e, 2));
            for f in &found {
                println!("{}\t{}", f.rel_path, fmt_time(f.modified));
            }

            if let Ok(rt) = tokio::runtime::Runtime::new() {
                if let Ok(pool) = rt.block_on(db_connect()) {
                    let d = format!(".{} > {} kib у {} -> {} файлів", ext, kib, dir, found.len());
                    rt.block_on(db_save(&pool, "search", &d));
                }
            }
        }
        _ => {
            fail("Невідомі аргументи", 1);
    }
}

    
}

fn fmt_time(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

async fn db_connect() -> Result<SqlitePool, String> {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite://history.db?mode=rwc")
        .await
        .map_err(|e| format!("не вдалося відкрити БД history.db: {e}"))?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at TEXT NOT NULL,
            kind TEXT NOT NULL,
            details TEXT NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("не вдалося створити таблицю: {e}"))?;
    Ok(pool)
}

async fn db_save(pool: &SqlitePool, kind: &str, details: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let _ = sqlx::query("INSERT INTO history (at, kind, details) VALUES (?, ?, ?)")
        .bind(now)
        .bind(kind)
        .bind(details)
        .execute(pool)
        .await;
}

async fn db_load(pool: &SqlitePool) -> Vec<(String, String, String)> {
    sqlx::query("SELECT at, kind, details FROM history ORDER BY id DESC LIMIT 50")
        .fetch_all(pool)
        .await
        .unwrap_or_default()
        .iter()
        .map(|r| (r.get("at"), r.get("kind"), r.get("details")))
        .collect()
}

#[derive(PartialEq)]
enum Tab {
    Sync,
    Search,
    History,
    Help,
}

struct App {
    error: Option<String>,
    rt: tokio::runtime::Runtime,
    pool: SqlitePool,
    tab: Tab,

    dir1: String,
    dir2: String,
    dry_run: bool,
    sync_log: Vec<String>,

    search_dir: String,
    ext: String,
    min_kib: String,
    results: Vec<FileInfo>,

    history: Vec<(String, String, String)>,
}

impl App {
    fn new() -> Result<Self, String> {
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        let pool = rt.block_on(db_connect())?;
        Ok(Self {
            error: None,
            rt,
            pool,
            tab: Tab::Sync,
            dir1: String::new(),
            dir2: String::new(),
            dry_run: true,
            sync_log: vec![],
            search_dir: String::new(),
            ext: "txt".into(),
            min_kib: "0".into(),
            results: vec![],
            history: vec![],
        })
    }

    fn save(&self, kind: &str, details: String) {
        self.rt.block_on(db_save(&self.pool, kind, &details));
    }

    fn ui_sync(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Папка 1:");
            ui.text_edit_singleline(&mut self.dir1);
        });
        ui.horizontal(|ui| {
            ui.label("Папка 2:");
            ui.text_edit_singleline(&mut self.dir2);
        });
        ui.checkbox(&mut self.dry_run, "Тільки показати (нічого не видаляти)");
        if ui.button("Синхронізувати").clicked() {
            match sync(Path::new(&self.dir1), Path::new(&self.dir2), self.dry_run) {
                Ok(log) => {
                    self.error = None;
                    self.save("sync", log.join("; "));
                    self.sync_log = log;
                }
                Err(e) => self.error = Some(e),
            }
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for line in &self.sync_log {
                ui.label(line);
            }
        });
    }

    fn ui_search(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Папка DIR:");
            ui.text_edit_singleline(&mut self.search_dir);
        });
        ui.horizontal(|ui| {
            ui.label("Розширення:");
            ui.add(egui::TextEdit::singleline(&mut self.ext).desired_width(60.0));
            ui.label("Більше (kib):");
            ui.add(egui::TextEdit::singleline(&mut self.min_kib).desired_width(60.0));
            if ui.button("Знайти").clicked() {
                let res = parse_kib(&self.min_kib)
                    .and_then(|kib| search(Path::new(&self.search_dir), &self.ext, kib).map(|r| (kib, r)));
                match res {
                    Ok((kib, found)) => {
                        self.error = None;
                        self.save(
                            "search",
                            format!(".{} > {} kib у {} -> {} файлів", self.ext, kib, self.search_dir, found.len()),
                        );
                        self.results = found;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        });
        ui.label(format!("Знайдено: {}", self.results.len()));
        ui.separator();
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("table").striped(true).show(ui, |ui| {
                ui.strong("Файл (відносно DIR)");
                ui.strong("Остання зміна");
                ui.end_row();
                for f in &self.results {
                    ui.label(&f.rel_path);
                    ui.label(fmt_time(f.modified));
                    ui.end_row();
                }
            });
        });
    }

    fn ui_history(&mut self, ui: &mut egui::Ui) {
        if ui.button("Оновити з БД").clicked() {
            self.history = self.rt.block_on(db_load(&self.pool));
        }
        ui.separator();
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("hist").striped(true).show(ui, |ui| {
                ui.strong("Час");
                ui.strong("Дія");
                ui.strong("Результат");
                ui.end_row();
                for (at, kind, details) in &self.history {
                    ui.label(at);
                    ui.label(kind);
                    ui.label(details);
                    ui.end_row();
                }
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Sync, "Синхронізація");
            ui.selectable_value(&mut self.tab, Tab::Search, "Пошук файлів");
            ui.selectable_value(&mut self.tab, Tab::History, "Історія (SQLite)");
            ui.selectable_value(&mut self.tab, Tab::Help, "Довідка");
        });
        ui.separator();
        if let Some(e) = &self.error {
            ui.colored_label(egui::Color32::RED, format!("Error: {e}"));
            ui.separator();
        }
        match self.tab {
            Tab::Help => {
                ui.label(egui::RichText::new(help_text()).monospace());
            }
            Tab::Sync => self.ui_sync(ui),
            Tab::Search => self.ui_search(ui),
            Tab::History => self.ui_history(ui),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{}", help_text());
        return;
    }
    if !args.is_empty() {
        run_cli(&args);
        return;
    }

    let app = App::new().unwrap_or_else(|e| fail(&e, 1));
    if let Err(e) = eframe::run_native(
        "File Lab",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(app))),
    ) {
        fail(&format!("не вдалося запустити вікно: {e}"), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sync_rules() {
        let base = std::env::temp_dir().join("file_lab_test");
        let _ = fs::remove_dir_all(&base);
        let (a, b) = (base.join("a"), base.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let old = SystemTime::now() - Duration::from_secs(1000);
        let set = |p: &Path, t| fs::File::create(p).unwrap().set_modified(t).unwrap();
        set(&a.join("newer_in_2.txt"), old);
        set(&b.join("newer_in_2.txt"), SystemTime::now());
        set(&a.join("older_in_2.txt"), SystemTime::now());
        set(&b.join("older_in_2.txt"), old);
        set(&a.join("only_1.txt"), old);
        set(&b.join("only_2.txt"), old);
        sync(&a, &b, false).unwrap();
        assert!(!a.join("newer_in_2.txt").exists());
        assert!(a.join("older_in_2.txt").exists());
        assert!(a.join("only_1.txt").exists());
        assert!(b.join("only_2.txt").exists());
    }

    #[test]
    fn find_stats_rules() {
        let base = std::env::temp_dir().join("file_lab_search_test");
        let _ = fs::remove_dir_all(&base);
        let sub = base.join("nested");
        fs::create_dir_all(&sub).unwrap();

        fs::write(base.join("exact_1kb.txt"), vec![b'a'; 1024]).unwrap();
        fs::write(base.join("big.txt"), vec![b'a'; 1025]).unwrap();
        fs::write(sub.join("nested_big.TXT"), vec![b'a'; 2048]).unwrap();
        fs::write(base.join("other.log"), vec![b'a'; 2048]).unwrap();

        let res = search(&base, ".txt", 1).unwrap();
        let mut paths: Vec<String> = res.into_iter().map(|f| f.rel_path).collect();
        paths.sort();
        assert_eq!(paths, vec!["big.txt", "nested/nested_big.TXT"]);

        let all = search(&base, "*", 0).unwrap();
        assert_eq!(all.len(), 4);

        assert!(search(&base.join("missing_dir"), "txt", 0).is_err());
        assert!(search(&base.join("big.txt"), "txt", 0).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
