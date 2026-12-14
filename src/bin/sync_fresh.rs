use std::path::Path;
use std::env;
use unix_tools::*;


fn help(err_code: i32, msg: Option<&str>, exec_file_name: &str) -> ! {
    if let Some(m) = msg {
        eprintln!("Помилка: {}\n", m);
    }
    println!("=== ДОВІДКА ===");
    println!("Використання: {} DIR DIR_DIFF", exec_file_name);
    println!("Опис: Порівнює файли в двох директоріях. Якщо файл у DIR старіший за однойменний файл у DIR_DIFF (або має таку ж дату), він видаляється.");
    println!("Приклад: {} /test_dir /test_diff_dir", exec_file_name);
    std::process::exit(err_code);
}

fn main () {
    let args: Vec<String> = env::args().collect();
    let file_exec_name = args.get(0).unwrap();
    
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        help(0, None, file_exec_name);
    }

    if args.len() != 3 {
        help(1,
             Some(format!("Кількість аругеменітв повинна бути 3, передано {}", args.len()-1).as_str()),
             file_exec_name
            )
    }

    let dir = Path::new(&args[1]);
    let diff = Path::new(&args[2]);

    if !dir.is_dir() || !diff.is_dir() {
        help(2, Some("Одна або обидві директорії не існують!"), file_exec_name);
    }
}