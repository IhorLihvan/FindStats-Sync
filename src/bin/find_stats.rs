use std::{env, fs};
use unix_tools::*;
use std::path::Path;
use walkdir::WalkDir;
use chrono::{DateTime, Local};
use std::collections::HashSet;

fn help(err_code: i32, msg: Option<&str>, exec_file_name: &str) -> ! {
    if let Some(m) = msg {
        eprintln!("Помилка: {}\n", m);
    }
    println!("=== ДОВІДКА ===");
    println!("Використання: {} DIR EXT MIN_KB", exec_file_name);
    println!("Опис: Шукає файли у DIR рекурсивно заданого розширення EXT, розмір яких перевищує MIN_KB кілобайтів.");
    println!("Приклад: {} /test_fodler xml 10", exec_file_name);
    std::process::exit(err_code);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let file_exec_name = args.get(0).unwrap();
    
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        help(0, None, file_exec_name);
    }

    if args.len() != 4 {
        help(1,
             Some(format!("Кількість аругеменітв повинна бути 3, передано {}", args.len()-1).as_str()),
             file_exec_name
            )
    }

    let dir = Path::new(&args[1]);
    let ext: String = match &args[2].starts_with(".") {true => args[2].to_string(), false => String::from(".")+&args[2]};
    let kib: f64 = match args[3].parse::<f64>() {
        Ok(mb) if mb > 0.0 => mb,
        Ok(_) => help(2, Some("KiB Повинно бути більше нуля"), file_exec_name),
        Err(_) => help(1, Some("KiB Повинно бути число"), file_exec_name),
    };

    println!("{}, {}", ext, kib);

    if !dir.is_dir() {
         help(2, Some("Директорія не існує!"), file_exec_name);
    }

    let mut count: usize = 0;
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();
    

    for entry in WalkDir::new(dir).follow_links(false).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() { continue; }

        let file_ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if file_ext != ext {
            continue;
        }

        // Перевіряємо розмір строго більше min_kib
        if (meta.len() as f64 / 1024.0) <= kib {
            continue;
        }

        // Перевірка на hardlinks через (dev, ino) з твоєї бібліотеки
        let Ok(file_id) = get_file_id(path) else {
            continue;
        };
        if !seen_inodes.insert(file_id) {
            continue;
        }

        // Форматування дати модифікації та вивід
        let mtime_str = match meta.modified() {
            Ok(mtime) => {
                let dt: DateTime<Local> = mtime.into();
                dt.format("%Y-%m-%d %H:%M:%S").to_string()
            }
            Err(_) => String::from("0000-00-00 00:00:00"),
        };

        count += 1;
        println!("{}\t{}", mtime_str, path.display());
    }
}