fn main() {
    use pulldown_cmark::{Event, Options, Parser};
    let text = std::env::args().nth(1).map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap_or_else(|| {
            // Representative text resembling the broken session:
            "Все текстовые пути переведены на LayoutJob с `break_anywhere: true` + явный `max_width = wrap_width`:\n\n| Путь | Было | Стало |\n|---|---|---|\n| markdown параграфы | LayoutJob `break_anywhere: false` | `true` |\n| ToolResult | `ui.label(RichText)` | LayoutJob |\n| User | `horizontal_wrapped` + plain labels | LayoutJob (prefix + content секции) |\n\nGalley теперь физически не может быть шире border + `union` не срабатывает.\n\nОчень длинная строка без пробелов /Users/olegkolokolov/Projects/PIAssistent/stt-comparator/src/app.rs/очень/длинный/путь/который/не/должен/выходить/за/рамку должна переноситься посимвольно.\n".to_string()
        });
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TABLES);
    for ev in Parser::new_ext(&text, opts) {
        match &ev {
            Event::Text(t) => println!("Text({:?})", t.chars().take(40).collect::<String>()),
            Event::Code(c) => println!("Code({:?})", c),
            other => println!("{:?}", other),
        }
    }
}
