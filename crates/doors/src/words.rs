// Made from words/ by `bin/make words`. Don't edit.
use crate::device::InLanguage;
pub(crate) fn adding_is_folder(language: InLanguage) -> String {
    match language {
        InLanguage::English => "it is a folder, and only files can be added.",
        InLanguage::Chinese => "这是一个文件夹，只能添加文件。",
        InLanguage::Persian => "این یک پوشه است و فقط فایل می‌توان افزود.",
    }
    .into()
}
pub(crate) fn adding_not_allowed(language: InLanguage) -> String {
    match language {
        InLanguage::English => "the folder of the attachments lies outside your graph, and you have to allow it first.",
        InLanguage::Chinese => "附件文件夹位于图谱之外，需要先允许访问。",
        InLanguage::Persian => "پوشهٔ پیوست‌ها بیرون از گراف شماست و ابتدا باید اجازهٔ آن را بدهید.",
    }
    .into()
}
pub(crate) fn cannot_get_web_kit(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Install the package of WebKitGTK 4.1 of your distribution and start Tine again.",
        InLanguage::Chinese => "请安装你的发行版提供的 WebKitGTK 4.1 软件包，然后重新启动 Tine。",
        InLanguage::Persian => "بستهٔ WebKitGTK 4.1 را از توزیع خود نصب کنید و Tine را دوباره باز کنید.",
    }
    .into()
}
pub(crate) fn cannot_get_web_view(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "Install the “WebView2 Runtime” from Microsoft (free, at https://go.microsoft.com/fwlink/p/?LinkId=2124703) and start Tine again. The installer of Tine does this by itself."
        }
        InLanguage::Chinese => {
            "请从 Microsoft 安装“WebView2 Runtime”（免费，网址：https://go.microsoft.com/fwlink/p/?LinkId=2124703），然后重新启动 Tine。Tine 的安装程序会自动安装它。"
        }
        InLanguage::Persian => {
            "«WebView2 Runtime» را از Microsoft نصب کنید (رایگان است: https://go.microsoft.com/fwlink/p/?LinkId=2124703) و Tine را دوباره باز کنید. نصب‌کنندهٔ Tine آن را خودش نصب می‌کند."
        }
    }
    .into()
}
pub(crate) fn cannot_newer_system(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Update your system and start Tine again.",
        InLanguage::Chinese => "请更新你的系统，然后重新启动 Tine。",
        InLanguage::Persian => "سیستم خود را به‌روز کنید و Tine را دوباره باز کنید.",
    }
    .into()
}
pub(crate) fn cannot_no_engine(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine can’t start: what draws its pages is missing on this system.",
        InLanguage::Chinese => "Tine 无法启动：此系统缺少显示页面所需的组件。",
        InLanguage::Persian => "Tine باز نمی‌شود: چیزی که صفحه‌هایش را نشان می‌دهد در این سیستم نیست.",
    }
    .into()
}
pub(crate) fn cannot_old_engine(language: InLanguage, needs: &str, has: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Tine can’t start: it needs WebKitGTK {needs} or newer, and this system has {has}."
        ),
        InLanguage::Chinese => format!("Tine 无法启动：它需要 WebKitGTK {needs} 或更高版本，而此系统的版本是 {has}。"),
        InLanguage::Persian => format!(
            "Tine باز نمی‌شود: به WebKitGTK نسخهٔ {needs} یا تازه‌تر نیاز دارد و نسخهٔ این سیستم {has} است."
        ),
    }
}
pub(crate) fn cannot_start(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine can’t start.",
        InLanguage::Chinese => "Tine 无法启动。",
        InLanguage::Persian => "Tine باز نمی‌شود.",
    }
    .into()
}
pub(crate) fn cannot_window(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine couldn’t open a window.",
        InLanguage::Chinese => "Tine 无法打开窗口。",
        InLanguage::Persian => "Tine نتوانست پنجره‌ای باز کند.",
    }
    .into()
}
pub(crate) fn capture_name(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Quick capture",
        InLanguage::Chinese => "快速记录",
        InLanguage::Persian => "یادداشت سریع",
    }
    .into()
}
pub(crate) fn closing_again(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Try again",
        InLanguage::Chinese => "重试",
        InLanguage::Persian => "تلاش دوباره",
    }
    .into()
}
pub(crate) fn closing_anyway(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Close anyway",
        InLanguage::Chinese => "仍然关闭",
        InLanguage::Persian => "به هر حال بستن",
    }
    .into()
}
pub(crate) fn closing_back(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Go back",
        InLanguage::Chinese => "返回",
        InLanguage::Persian => "بازگشت",
    }
    .into()
}
pub(crate) fn closing_copied(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Copied. It can be pasted until something else is copied, also when Tine has ended.",
        InLanguage::Chinese => "已复制。在复制其他内容之前都可粘贴，即使 Tine 已退出。",
        InLanguage::Persian => "کپی شد. تا وقتی چیز دیگری کپی نکنید، حتی پس از بسته شدن Tine، می‌توانید آن را بچسبانید.",
    }
    .into()
}
pub(crate) fn closing_copy(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Copy",
        InLanguage::Chinese => "复制",
        InLanguage::Persian => "کپی",
    }
    .into()
}
pub(crate) fn closing_end(language: InLanguage) -> String {
    match language {
        InLanguage::English => "End Tine anyway",
        InLanguage::Chinese => "仍然退出 Tine",
        InLanguage::Persian => "خروج از Tine به هر حال",
    }
    .into()
}
pub(crate) fn closing_files(language: InLanguage, names: &str) -> String {
    match language {
        InLanguage::English => format!("Files are still on their way into your notes: {names}"),
        InLanguage::Chinese => format!("文件仍在加入笔记中：{names}"),
        InLanguage::Persian => format!("فایل‌ها هنوز در حال افزودن به یادداشت‌های شما هستند: {names}"),
    }
}
pub(crate) fn closing_files_lost(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "Wait, and this window closes by itself. If you close it anyway, they are not put beside your notes, and nothing links to them."
        }
        InLanguage::Chinese => "请稍候，完成后窗口会自动关闭。若现在强行关闭，这些文件不会加入笔记，也不会生成链接。",
        InLanguage::Persian => {
            "صبر کنید تا این پنجره خودش بسته شود. اگر به هر حال ببندید، به یادداشت‌ها افزوده نمی‌شوند و پیوندی به آن‌ها ساخته نمی‌شود."
        }
    }
    .into()
}
pub(crate) fn closing_kept(language: InLanguage) -> String {
    match language {
        InLanguage::English => "What you wrote is kept in Tine's own folder. It is saved when you open Tine again.",
        InLanguage::Chinese => "你写的内容已保存在 Tine 自己的文件夹中，下次打开 Tine 时会自动保存。",
        InLanguage::Persian => "نوشته‌های شما در پوشهٔ خود Tine نگهداری می‌شود و هنگام باز کردن دوباره ذخیره خواهد شد.",
    }
    .into()
}
pub(crate) fn closing_lost(language: InLanguage) -> String {
    match language {
        InLanguage::English => "If you end Tine now, what you wrote there last is lost.",
        InLanguage::Chinese => "若现在退出 Tine，你最后输入的内容将会丢失。",
        InLanguage::Persian => "اگر اکنون از Tine خارج شوید، آخرین نوشته‌هایتان از دست می‌رود.",
    }
    .into()
}
pub(crate) fn closing_no_answer(language: InLanguage) -> String {
    match language {
        InLanguage::English => "This window doesn't answer.",
        InLanguage::Chinese => "此窗口无响应。",
        InLanguage::Persian => "این پنجره پاسخ نمی‌دهد.",
    }
    .into()
}
pub(crate) fn closing_saved(language: InLanguage, time: &str) -> String {
    match language {
        InLanguage::English => format!("What you typed is saved up to {time}. Wait, or close it anyway?"),
        InLanguage::Chinese => format!("你输入的内容已保存到 {time}。要等待还是仍然关闭？"),
        InLanguage::Persian => format!("نوشته‌های شما تا ساعت {time} ذخیره شده است. صبر کنید یا به هر حال ببندید؟"),
    }
}
pub(crate) fn closing_unsaved(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Not saved yet:",
        InLanguage::Chinese => "尚未保存：",
        InLanguage::Persian => "هنوز ذخیره نشده:",
    }
    .into()
}
pub(crate) fn closing_unsaved_page(language: InLanguage, name: &str, why: &str) -> String {
    match language {
        InLanguage::English => format!("{name} ({why})"),
        InLanguage::Chinese => format!("{name}（{why}）"),
        InLanguage::Persian => format!("{name} ({why})"),
    }
}
pub(crate) fn closing_unsaved_text(language: InLanguage, begins: &str, name: &str, why: &str) -> String {
    match language {
        InLanguage::English => format!("“{begins}”, taken off {name} ({why})"),
        InLanguage::Chinese => format!("“{begins}”，来自 {name}（{why}）"),
        InLanguage::Persian => format!("«{begins}»، برداشته‌شده از {name} ({why})"),
    }
}
pub(crate) fn closing_wait(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Wait",
        InLanguage::Chinese => "等待",
        InLanguage::Persian => "منتظر ماندن",
    }
    .into()
}
pub(crate) fn closing_white(language: InLanguage) -> String {
    match language {
        InLanguage::English => "This window could not be shown.",
        InLanguage::Chinese => "无法显示此窗口。",
        InLanguage::Persian => "نمایش این پنجره ممکن نشد.",
    }
    .into()
}
pub(crate) fn closing_white_about(language: InLanguage, why: &str) -> String {
    match language {
        InLanguage::English => format!("Your notes are as they were. What went wrong: {why}"),
        InLanguage::Chinese => format!("你的笔记保持原样。出错原因：{why}"),
        InLanguage::Persian => format!("یادداشت‌هایتان همان‌گونه که بودند مانده‌اند. آنچه خطا داد: {why}"),
    }
}
pub(crate) fn closing_white_close(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Close it",
        InLanguage::Chinese => "关闭窗口",
        InLanguage::Persian => "بستن پنجره",
    }
    .into()
}
pub(crate) fn device_empty(language: InLanguage) -> String {
    match language {
        InLanguage::English => "empty",
        InLanguage::Chinese => "文件为空",
        InLanguage::Persian => "خالی است",
    }
    .into()
}
pub(crate) fn device_no_name(language: InLanguage) -> String {
    match language {
        InLanguage::English => "a setting without a name",
        InLanguage::Chinese => "设置项缺少名称",
        InLanguage::Persian => "تنظیم بدون نام",
    }
    .into()
}
pub(crate) fn diagnostic_busy(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Another program is using the file. Close it there and try again.",
        InLanguage::Chinese => "另一个程序正在使用该文件。请在那里关闭它后重试。",
        InLanguage::Persian => "برنامهٔ دیگری از فایل استفاده می‌کند. آن را آنجا ببندید و دوباره تلاش کنید.",
    }
    .into()
}
pub(crate) fn diagnostic_cancel(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Cancel",
        InLanguage::Chinese => "取消",
        InLanguage::Persian => "لغو",
    }
    .into()
}
pub(crate) fn diagnostic_current(language: InLanguage) -> String {
    match language {
        InLanguage::English => "This run",
        InLanguage::Chinese => "本次运行",
        InLanguage::Persian => "اجرای کنونی",
    }
    .into()
}
pub(crate) fn diagnostic_denied(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine can’t write here. Check the file and folder permissions.",
        InLanguage::Chinese => "Tine 无法在此写入。请检查文件和文件夹的权限。",
        InLanguage::Persian => "Tine نمی‌تواند اینجا بنویسد. دسترسی‌های فایل و پوشه را بررسی کنید.",
    }
    .into()
}
pub(crate) fn diagnostic_event_answer_failed(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Answer failed",
        InLanguage::Chinese => "回应失败",
        InLanguage::Persian => "پاسخ ناموفق",
    }
    .into()
}
pub(crate) fn diagnostic_event_cannot_back_up(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Cannot back up",
        InLanguage::Chinese => "无法备份",
        InLanguage::Persian => "پشتیبان‌گیری ممکن نیست",
    }
    .into()
}
pub(crate) fn diagnostic_event_cannot_log(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Cannot write log",
        InLanguage::Chinese => "无法写入日志",
        InLanguage::Persian => "نوشتن گزارش رخداد ممکن نیست",
    }
    .into()
}
pub(crate) fn diagnostic_event_cannot_read(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Cannot read file",
        InLanguage::Chinese => "无法读取文件",
        InLanguage::Persian => "فایل خواندنی نیست",
    }
    .into()
}
pub(crate) fn diagnostic_event_changed_elsewhere(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Changed elsewhere",
        InLanguage::Chinese => "在别处被更改",
        InLanguage::Persian => "در جای دیگر تغییر کرده",
    }
    .into()
}
pub(crate) fn diagnostic_event_core_fell(language: InLanguage, place: &str) -> String {
    match language {
        InLanguage::English => format!("The window’s core fell at {place}"),
        InLanguage::Chinese => format!("窗口内核在 {place} 处崩溃"),
        InLanguage::Persian => format!("هستهٔ پنجره در {place} از کار افتاد"),
    }
}
pub(crate) fn diagnostic_event_drawing_failed(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Drawing failed",
        InLanguage::Chinese => "绘制失败",
        InLanguage::Persian => "رسم ناموفق",
    }
    .into()
}
pub(crate) fn diagnostic_event_drive_full(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Drive full",
        InLanguage::Chinese => "磁盘已满",
        InLanguage::Persian => "دیسک پر است",
    }
    .into()
}
pub(crate) fn diagnostic_event_edit(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Edit",
        InLanguage::Chinese => "编辑",
        InLanguage::Persian => "ویرایش",
    }
    .into()
}
pub(crate) fn diagnostic_event_file_busy(language: InLanguage) -> String {
    match language {
        InLanguage::English => "File busy",
        InLanguage::Chinese => "文件被占用",
        InLanguage::Persian => "فایل مشغول است",
    }
    .into()
}
pub(crate) fn diagnostic_event_folder_gone(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Folder gone",
        InLanguage::Chinese => "文件夹不见了",
        InLanguage::Persian => "پوشه از دست رفته",
    }
    .into()
}
pub(crate) fn diagnostic_event_input_method(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Input method stalled",
        InLanguage::Chinese => "输入法停滞",
        InLanguage::Persian => "روش ورودی گیر کرد",
    }
    .into()
}
pub(crate) fn diagnostic_event_key_to_frame(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Key to frame",
        InLanguage::Chinese => "按键到画面",
        InLanguage::Persian => "کلید تا تصویر",
    }
    .into()
}
pub(crate) fn diagnostic_event_missing_template(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Template missing",
        InLanguage::Chinese => "缺少模板",
        InLanguage::Persian => "الگو پیدا نیست",
    }
    .into()
}
pub(crate) fn diagnostic_event_no_rights(language: InLanguage) -> String {
    match language {
        InLanguage::English => "No write permission",
        InLanguage::Chinese => "没有写入权限",
        InLanguage::Persian => "اجازهٔ نوشتن نیست",
    }
    .into()
}
pub(crate) fn diagnostic_event_notice(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Notice",
        InLanguage::Chinese => "提示",
        InLanguage::Persian => "پیام",
    }
    .into()
}
pub(crate) fn diagnostic_event_opening(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Opening",
        InLanguage::Chinese => "打开中",
        InLanguage::Persian => "باز شدن",
    }
    .into()
}
pub(crate) fn diagnostic_event_query(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Query",
        InLanguage::Chinese => "查询",
        InLanguage::Persian => "پرس‌وجو",
    }
    .into()
}
pub(crate) fn diagnostic_event_read_only(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Read only",
        InLanguage::Chinese => "只读",
        InLanguage::Persian => "فقط خواندنی",
    }
    .into()
}
pub(crate) fn diagnostic_event_references(language: InLanguage) -> String {
    match language {
        InLanguage::English => "References",
        InLanguage::Chinese => "引用",
        InLanguage::Persian => "ارجاع‌ها",
    }
    .into()
}
pub(crate) fn diagnostic_event_refusal(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Action refused",
        InLanguage::Chinese => "操作被拒绝",
        InLanguage::Persian => "کار پذیرفته نشد",
    }
    .into()
}
pub(crate) fn diagnostic_event_search(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Search",
        InLanguage::Chinese => "搜索",
        InLanguage::Persian => "جستجو",
    }
    .into()
}
pub(crate) fn diagnostic_event_typed(language: InLanguage, count: &str) -> String {
    match language {
        InLanguage::English => format!("Typed {count}"),
        InLanguage::Chinese => format!("已输入 {count}"),
        InLanguage::Persian => format!("تایپ شد: {count}"),
    }
}
pub(crate) fn diagnostic_event_unsaved(language: InLanguage) -> String {
    match language {
        InLanguage::English => "File not saved",
        InLanguage::Chinese => "文件未保存",
        InLanguage::Persian => "فایل ذخیره نشد",
    }
    .into()
}
pub(crate) fn diagnostic_event_window(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Window opened",
        InLanguage::Chinese => "窗口已打开",
        InLanguage::Persian => "پنجره باز شد",
    }
    .into()
}
pub(crate) fn diagnostic_event_window_lost(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Window lost",
        InLanguage::Chinese => "窗口丢失",
        InLanguage::Persian => "پنجره از دست رفت",
    }
    .into()
}
pub(crate) fn diagnostic_finished(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Closed normally",
        InLanguage::Chinese => "正常关闭",
        InLanguage::Persian => "عادی بسته شد",
    }
    .into()
}
pub(crate) fn diagnostic_full(language: InLanguage) -> String {
    match language {
        InLanguage::English => "The drive is full. Free some space so Tine can save.",
        InLanguage::Chinese => "磁盘已满。请腾出一些空间，以便 Tine 保存。",
        InLanguage::Persian => "حافظهٔ دیسک پر است. کمی جا باز کنید تا Tine بتواند ذخیره کند.",
    }
    .into()
}
pub(crate) fn diagnostic_gone(language: InLanguage) -> String {
    match language {
        InLanguage::English => "The graph folder is missing. Check the drive and reopen the graph.",
        InLanguage::Chinese => "图谱文件夹不见了。请检查磁盘，然后重新打开图谱。",
        InLanguage::Persian => "پوشهٔ گراف پیدا نیست. دیسک را بررسی کنید و گراف را دوباره باز کنید.",
    }
    .into()
}
pub(crate) fn diagnostic_interrupted(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Didn’t finish closing",
        InLanguage::Chinese => "未正常关闭",
        InLanguage::Persian => "بسته شدن کامل نشد",
    }
    .into()
}
pub(crate) fn diagnostic_not_copied(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine copies the folder first and saves right after.",
        InLanguage::Chinese => "Tine 先复制文件夹，随后立即保存。",
        InLanguage::Persian => "Tine اول از پوشه رونوشت می‌گیرد و بلافاصله بعد ذخیره می‌کند.",
    }
    .into()
}
pub(crate) fn diagnostic_previous(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Previous run",
        InLanguage::Chinese => "上次运行",
        InLanguage::Persian => "اجرای پیشین",
    }
    .into()
}
pub(crate) fn diagnostic_reading(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Still reading",
        InLanguage::Chinese => "仍在读取",
        InLanguage::Persian => "هنوز در حال خواندن",
    }
    .into()
}
pub(crate) fn diagnostic_save(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Save report",
        InLanguage::Chinese => "保存报告",
        InLanguage::Persian => "ذخیرهٔ گزارش",
    }
    .into()
}
pub(crate) fn diagnostic_size(language: InLanguage, pages: &str, blocks: &str, unread: &str) -> String {
    match language {
        InLanguage::English => format!("Pages {pages} · Blocks {blocks} · Unreadable {unread}"),
        InLanguage::Chinese => format!("页面 {pages} · 块 {blocks} · 无法读取 {unread}"),
        InLanguage::Persian => format!("صفحه‌ها {pages} · بلوک‌ها {blocks} · خوانده‌نشدنی {unread}"),
    }
}
pub(crate) fn diagnostic_slowest(language: InLanguage, duration: &str, at: &str) -> String {
    match language {
        InLanguage::English => format!("Slowest key to frame {duration} ms at {at} ms"),
        InLanguage::Chinese => format!("按键到画面最慢 {duration} 毫秒，发生于 {at} 毫秒处"),
        InLanguage::Persian => format!("کندترین فاصلهٔ کلید تا تصویر {duration} میلی‌ثانیه، در {at} میلی‌ثانیه"),
    }
}
pub(crate) fn diagnostic_typing(language: InLanguage, letters: &str, stalls: &str) -> String {
    match language {
        InLanguage::English => format!("Letters typed {letters} · Stalls over 100 ms {stalls}"),
        InLanguage::Chinese => format!("输入字符 {letters} · 超过 100 毫秒的卡顿 {stalls}"),
        InLanguage::Persian => format!("نویسه‌های تایپ‌شده {letters} · مکث‌های بیش از ۱۰۰ میلی‌ثانیه {stalls}"),
    }
}
pub(crate) fn diagnostic_unsaved(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Tine can’t save this file. Check the drive and the folder.",
        InLanguage::Chinese => "Tine 无法保存此文件。请检查磁盘和文件夹。",
        InLanguage::Persian => "Tine نمی‌تواند این فایل را ذخیره کند. دیسک و پوشه را بررسی کنید.",
    }
    .into()
}
pub(crate) fn graph_another(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Another graph stands here now",
        InLanguage::Chinese => "此处现在是另一个图谱",
        InLanguage::Persian => "اکنون گراف دیگری اینجاست",
    }
    .into()
}
pub(crate) fn graph_around(language: InLanguage, graph: &str, folder: &str) -> String {
    match language {
        InLanguage::English => format!("{graph}, which is open, lies inside {folder}. Close that first."),
        InLanguage::Chinese => format!("已打开的 {graph} 位于 {folder} 内部。请先关闭前者。"),
        InLanguage::Persian => format!("{graph} که باز است درون {folder} قرار دارد. نخست آن را ببندید."),
    }
}
pub(crate) fn graph_bad_name(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "A folder can't have this name on every system. It must not be empty or longer than 255 letters, begin with a dot, end with a dot or a blank, or contain / \\ < > : \" | ? *; and Windows keeps a few names for itself, such as CON."
        }
        InLanguage::Chinese => {
            "并非所有系统都允许用此名称命名文件夹。名称不能为空或超过 255 个字符，不能以点开头，不能以点或空格结尾，不能包含 / \\ < > : \" | ? *；Windows 还保留了少数名称，例如 CON。"
        }
        InLanguage::Persian => {
            "پوشه نمی‌تواند در همهٔ سیستم‌ها چنین نامی داشته باشد. نام نباید خالی یا درازتر از ۲۵۵ نویسه باشد، با نقطه آغاز شود، با نقطه یا فاصله پایان یابد، یا \u{2066}/ \\ < > : \" | ? *\u{2069} در آن باشد؛ و Windows چند نام مانند CON را برای خود نگه می‌دارد."
        }
    }
    .into()
}
pub(crate) fn graph_database(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "{folder} is a database graph of Logseq. Tine works with graphs of Markdown and Org files."
        ),
        InLanguage::Chinese => format!("{folder} 是 Logseq 的数据库图谱。Tine 只处理由 Markdown 和 Org 文件组成的图谱。"),
        InLanguage::Persian => format!(
            "{folder} گراف پایگاه‌داده‌ای Logseq است. Tine با گراف‌هایی از فایل‌های Markdown و Org کار می‌کند."
        ),
    }
}
pub(crate) fn graph_gone(language: InLanguage) -> String {
    match language {
        InLanguage::English => "The folder is gone or has another name",
        InLanguage::Chinese => "文件夹已不存在或已改名",
        InLanguage::Persian => "پوشه دیگر نیست یا نامش عوض شده است",
    }
    .into()
}
pub(crate) fn graph_inside_linux(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "{folder} lies inside Linux (WSL). If a program there writes while Tine is open, files can be damaged. Better keep the notes in a folder of Windows; Linux reaches it under /mnt/c. To open it all the same, choose it once more."
        ),
        InLanguage::Chinese => format!(
            "{folder} 位于 Linux（WSL）内部。如果 Tine 打开时那里有程序写入，文件可能会损坏。最好把笔记放在 Windows 的文件夹中；Linux 可以通过 /mnt/c 访问它。若仍要打开，请再选择一次。"
        ),
        InLanguage::Persian => format!(
            "{folder} درون لینوکس (WSL) است. اگر هنگام باز بودن Tine برنامه‌ای در آنجا بنویسد، ممکن است فایل‌ها آسیب ببینند. بهتر است یادداشت‌ها را در پوشه‌ای از ویندوز نگه دارید؛ لینوکس از راه ‎/mnt/c به آن دسترسی دارد. اگر باز هم می‌خواهید آن را باز کنید، یک بار دیگر انتخابش کنید."
        ),
    }
}
pub(crate) fn graph_name_taken(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "There is something at {folder} already. Choose another name, or open that folder."
        ),
        InLanguage::Chinese => format!("{folder} 处已有内容。请换一个名称，或打开该文件夹。"),
        InLanguage::Persian => format!("در {folder} از پیش چیزی هست. نام دیگری برگزینید یا همان پوشه را باز کنید."),
    }
}
pub(crate) fn graph_no_drive(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Its drive is not connected, or the folders above it are gone",
        InLanguage::Chinese => "其所在磁盘未连接，或其上级文件夹已不存在",
        InLanguage::Persian => "دیسک آن وصل نیست، یا پوشه‌های بالاتر از آن از میان رفته‌اند",
    }
    .into()
}
pub(crate) fn graph_no_folder(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!("There is no folder {folder}"),
        InLanguage::Chinese => format!("没有文件夹 {folder}"),
        InLanguage::Persian => format!("پوشه‌ای به نام {folder} نیست"),
    }
}
pub(crate) fn graph_no_notes(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "There are no notes in {folder}, that is, no Markdown or Org files. To begin anew, create a graph or choose an empty folder."
        ),
        InLanguage::Chinese => format!("{folder} 中没有笔记，即没有 Markdown 或 Org 文件。要从头开始，请新建图谱或选择空文件夹。"),
        InLanguage::Persian => format!(
            "در {folder} یادداشتی نیست، یعنی هیچ فایل Markdown یا Org. برای آغازی تازه، گرافی بسازید یا پوشه‌ای خالی برگزینید."
        ),
    }
}
pub(crate) fn graph_no_socket(language: InLanguage, why: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Other programs can't reach this graph while it is open here: neither the command line nor another start of Tine. All else works, and your notes are saved. Why: {why}"
        ),
        InLanguage::Chinese => format!("此图谱在这里打开期间，其他程序无法访问它：命令行和再次启动的 Tine 都不行。其余一切正常，你的笔记会照常保存。原因：{why}"),
        InLanguage::Persian => format!(
            "تا وقتی این گراف اینجا باز است، برنامه‌های دیگر به آن دسترسی ندارند: نه خط فرمان و نه اجرای دوبارهٔ Tine. بقیهٔ چیزها کار می‌کند و یادداشت‌های شما ذخیره می‌شوند. دلیل: {why}"
        ),
    }
}
pub(crate) fn graph_not_allowed(language: InLanguage) -> String {
    match language {
        InLanguage::English => "You may not read this folder",
        InLanguage::Chinese => "你无权读取此文件夹",
        InLanguage::Persian => "اجازهٔ خواندن این پوشه را ندارید",
    }
    .into()
}
pub(crate) fn graph_not_made(language: InLanguage, folder: &str, why: &str) -> String {
    match language {
        InLanguage::English => format!("{folder} can't be made: {why}"),
        InLanguage::Chinese => format!("无法创建 {folder}：{why}"),
        InLanguage::Persian => format!("{folder} ساخته نشد: {why}"),
    }
}
pub(crate) fn graph_not_that_one(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "{folder} is not that graph, or Tine has opened it there already. The old entry stays, as text that is not saved yet may wait for it. To open this folder by itself, choose “Open folder…”."
        ),
        InLanguage::Chinese => format!(
            "{folder} 不是那个图谱，或 Tine 已在该处打开过它。旧条目会保留，因为可能还有未保存的文本在等待它。要单独打开此文件夹，请选择“打开文件夹…”。"
        ),
        InLanguage::Persian => format!(
            "{folder} آن گراف نیست، یا Tine پیش‌تر آن را آنجا باز کرده است. مدخل قدیمی می‌ماند، چون شاید متنی ذخیره‌نشده در انتظارش باشد. برای باز کردن خود این پوشه، «باز کردن پوشه…» را برگزینید."
        ),
    }
}
pub(crate) fn graph_unread(language: InLanguage, folder: &str, why: &str) -> String {
    match language {
        InLanguage::English => format!("{folder} can't be read: {why}"),
        InLanguage::Chinese => format!("无法读取 {folder}：{why}"),
        InLanguage::Persian => format!("{folder} خوانده نمی‌شود: {why}"),
    }
}
pub(crate) fn graph_which(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Name a folder.",
        InLanguage::Chinese => "请指定一个文件夹。",
        InLanguage::Persian => "نام پوشه‌ای را بدهید.",
    }
    .into()
}
pub(crate) fn graph_within(language: InLanguage, folder: &str, graph: &str) -> String {
    match language {
        InLanguage::English => format!("{folder} lies inside {graph}, which is open. Close that first."),
        InLanguage::Chinese => format!("{folder} 位于已打开的 {graph} 内部。请先关闭后者。"),
        InLanguage::Persian => format!("{folder} درون {graph} است که باز است. نخست آن را ببندید."),
    }
}
pub(crate) fn link_came(language: InLanguage, what: &str) -> String {
    match language {
        InLanguage::English => format!("Another program has sent a tine:// link: {what}"),
        InLanguage::Chinese => format!("另一个程序发来了 tine:// 链接：{what}"),
        InLanguage::Persian => format!("برنامهٔ دیگری یک پیوند \u{2066}tine://\u{2069} فرستاده است: {what}"),
    }
}
pub(crate) fn link_elsewhere(language: InLanguage) -> String {
    match language {
        InLanguage::English => "The graph of this tine:// link is open in another Tine, which was asked to show it.",
        InLanguage::Chinese => "此 tine:// 链接的图谱已在另一个 Tine 中打开，已请它显示。",
        InLanguage::Persian => {
            "گراف این پیوند \u{2066}tine://\u{2069} در یک Tine دیگر باز است و از آن خواسته شد نشانش دهد."
        }
    }
    .into()
}
pub(crate) fn link_malformed(language: InLanguage) -> String {
    match language {
        InLanguage::English => "This tine:// link can't be read, so nothing was opened.",
        InLanguage::Chinese => "无法读取此 tine:// 链接，因此未打开任何内容。",
        InLanguage::Persian => "این پیوند \u{2066}tine://\u{2069} خوانده نمی‌شود، پس چیزی باز نشد.",
    }
    .into()
}
pub(crate) fn link_no_block(language: InLanguage) -> String {
    match language {
        InLanguage::English => "A tine:// link is to a block that isn't in any of your graphs.",
        InLanguage::Chinese => "一个 tine:// 链接指向的块不在您的任何图谱中。",
        InLanguage::Persian => "یک پیوند \u{2066}tine://\u{2069} به بلوکی است که در هیچ‌یک از گراف‌های شما نیست.",
    }
    .into()
}
pub(crate) fn link_no_graph(language: InLanguage) -> String {
    match language {
        InLanguage::English => "This tine:// link is to a graph that isn't in your list of graphs.",
        InLanguage::Chinese => "此 tine:// 链接指向的图谱不在您的图谱列表中。",
        InLanguage::Persian => "این پیوند \u{2066}tine://\u{2069} به گرافی است که در فهرست گراف‌های شما نیست.",
    }
    .into()
}
pub(crate) fn link_no_graph_id(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "This graph has no identity of its own yet, as it is kept in Git, so there is no link to it. A link to a page can be copied."
        }
        InLanguage::Chinese => "此图谱保存在 Git 中，还没有自己的标识，因此没有指向它的链接。可以复制指向页面的链接。",
        InLanguage::Persian => {
            "این گراف در Git نگه داشته می‌شود و هنوز شناسه‌ای از خود ندارد، پس پیوندی به آن نیست. پیوند به یک صفحه را می‌توان کپی کرد."
        }
    }
    .into()
}
pub(crate) fn link_no_last_graph(language: InLanguage) -> String {
    match language {
        InLanguage::English => "There is no graph to open this tine:// link in yet.",
        InLanguage::Chinese => "还没有可以打开此 tine:// 链接的图谱。",
        InLanguage::Persian => "هنوز گرافی نیست که این پیوند \u{2066}tine://\u{2069} در آن باز شود.",
    }
    .into()
}
pub(crate) fn link_no_page(language: InLanguage, page: &str) -> String {
    match language {
        InLanguage::English => format!("A tine:// link is to the page “{page}”, and there is no such page."),
        InLanguage::Chinese => format!("一个 tine:// 链接指向页面“{page}”，但没有这个页面。"),
        InLanguage::Persian => format!("یک پیوند \u{2066}tine://\u{2069} به صفحهٔ «{page}» است و چنین صفحه‌ای نیست."),
    }
}
pub(crate) fn link_not_for_guide(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Other programs can't link to the Guide.",
        InLanguage::Chinese => "其他程序无法链接到指南。",
        InLanguage::Persian => "برنامه‌های دیگر نمی‌توانند به راهنما پیوند بدهند.",
    }
    .into()
}
pub(crate) fn link_search(language: InLanguage, text: &str) -> String {
    match language {
        InLanguage::English => format!("search for “{text}”"),
        InLanguage::Chinese => format!("搜索“{text}”"),
        InLanguage::Persian => format!("جستجوی «{text}»"),
    }
}
pub(crate) fn link_several(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "A tine:// link fits several of your graphs, as one is a copy of the other. Nothing was opened."
        }
        InLanguage::Chinese => "一个 tine:// 链接与您的多个图谱相符，因为其中一个是另一个的副本。未打开任何内容。",
        InLanguage::Persian => {
            "یک پیوند \u{2066}tine://\u{2069} با چند گراف شما جور است، چون یکی رونوشت دیگری است. چیزی باز نشد."
        }
    }
    .into()
}
pub(crate) fn link_today(language: InLanguage) -> String {
    match language {
        InLanguage::English => "today's journal",
        InLanguage::Chinese => "今天的日志",
        InLanguage::Persian => "روزنگار امروز",
    }
    .into()
}
pub(crate) fn plain_start_about(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "If the window looks wrong or empty, your own styles may be the reason. They stay in their file either way, and hold again at the next start. Shift+F1 switches them off and on at any time."
        }
        InLanguage::Chinese => "如果窗口显示异常或一片空白，可能是你自己的样式造成的。无论如何选择，样式都保留在文件中，下次启动时会重新生效。随时可按 Shift+F1 关闭或启用。",
        InLanguage::Persian => {
            "اگر پنجره درست دیده نمی‌شود یا خالی است، شاید از سبک‌های خودتان باشد. در هر حال در فایل می‌مانند و بار بعد دوباره برقرارند. با Shift+F1 هر وقت بخواهید خاموش و روشن می‌شوند."
        }
    }
    .into()
}
pub(crate) fn plain_start_ask(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Go on without your own styles?",
        InLanguage::Chinese => "不使用你自己的样式继续吗？",
        InLanguage::Persian => "بدون سبک‌های خودتان ادامه می‌دهید؟",
    }
    .into()
}
pub(crate) fn plain_start_with(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Keep my styles",
        InLanguage::Chinese => "保留我的样式",
        InLanguage::Persian => "سبک‌های خودم بمانند",
    }
    .into()
}
pub(crate) fn plain_start_without(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Without my styles",
        InLanguage::Chinese => "不使用我的样式",
        InLanguage::Persian => "بدون سبک‌های خودم",
    }
    .into()
}
pub(crate) fn publish_cli_doubtful(pages: &str) -> String {
    format!(
        "look at these: the word \"public\" stands in their first lines, but they are not marked, so they are published: {pages}"
    )
}
pub(crate) fn publish_cli_missing(files: &str) -> String {
    format!("these files are missing, and the website shows only their names: {files}")
}
pub(crate) fn publish_cli_new(pages: &str) -> String {
    format!("not in the website before: {pages}")
}
pub(crate) fn publish_cli_no_name() -> String {
    "a name is missing: --name NAME".into()
}
pub(crate) fn publish_cli_no_name_private() -> String {
    "the query stands on a page that is not published itself, so its name is not used for the website: give one with --name NAME".into()
}
pub(crate) fn publish_cli_no_query() -> String {
    "there is no query in this block".into()
}
pub(crate) fn publish_cli_no_query_to_show() -> String {
    "with --page there is no query that readers could see".into()
}
pub(crate) fn publish_cli_pages(n: &str) -> String {
    format!("published: {n}")
}
pub(crate) fn publish_cli_private(pages: &str) -> String {
    format!("not published, as they are marked as private: {pages}")
}
pub(crate) fn publish_cli_too_large(pages: &str) -> String {
    format!("these pages bring in too much from others, so the website has no text of them: {pages}")
}
pub(crate) fn publish_why_busy(language: InLanguage) -> String {
    match language {
        InLanguage::English => "A website is just being written there. Try again when that is done.",
        InLanguage::Chinese => "那里正在写入一个网站。请等它完成后重试。",
        InLanguage::Persian => "هم‌اکنون وبگاهی آنجا نوشته می‌شود. پس از پایان آن دوباره تلاش کنید.",
    }
    .into()
}
pub(crate) fn publish_why_changed(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "Nothing was written: what was to be published changed again and again meanwhile. Look once more and publish again."
        }
        InLanguage::Chinese => "未写入任何内容：期间要发布的内容一再变化。请再查看一次，然后重新发布。",
        InLanguage::Persian => {
            "چیزی نوشته نشد: آنچه باید منتشر می‌شد در این میان بارها تغییر کرد. یک بار دیگر ببینید و دوباره منتشر کنید."
        }
    }
    .into()
}
pub(crate) fn publish_why_copies(language: InLanguage, pages: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was published: these pages are copies that a sync service has laid beside others, and what has become private since may stand in them: {pages}. Mark each with “public:: false”, or rename it if it is a page of its own."
        ),
        InLanguage::Chinese => format!(
            "未发布任何内容：以下页面是同步服务在原页面旁放置的副本，其中可能还有此后已改为私密的内容：{pages}。请给每个页面标上“public:: false”；如果它本身就是独立的页面，请重命名。"
        ),
        InLanguage::Persian => format!(
            "چیزی منتشر نشد: این صفحه‌ها رونوشت‌هایی‌اند که یک سرویس همگام‌سازی کنار صفحه‌های دیگر گذاشته است، و شاید آنچه از آن پس خصوصی شده در آن‌ها باشد: {pages}. هر کدام را با «\u{2066}public:: false\u{2069}» نشان کنید، یا اگر صفحه‌ای جداگانه است نامش را تغییر دهید."
        ),
    }
}
pub(crate) fn publish_why_failed(language: InLanguage, why: &str) -> String {
    match language {
        InLanguage::English => format!("The website could not be written: {why}. What was there before is as it was."),
        InLanguage::Chinese => format!("无法写入网站：{why}。原有内容保持不变。"),
        InLanguage::Persian => format!("وبگاه نوشته نشد: {why}. آنچه پیش‌تر آنجا بود همان‌گونه مانده است."),
    }
}
pub(crate) fn publish_why_in_a_graph(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "The website can't be written into a graph or into Tine's own folder. Choose another place."
        }
        InLanguage::Chinese => "网站不能写入图谱或 Tine 自己的文件夹。请换一个位置。",
        InLanguage::Persian => "وبگاه را نمی‌توان درون یک گراف یا پوشهٔ خود Tine نوشت. جای دیگری برگزینید.",
    }
    .into()
}
pub(crate) fn publish_why_is_there(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was written: there is a website in {folder} already. It is replaced only if you ask for that (on the command line with --force)."
        ),
        InLanguage::Chinese => format!("未写入任何内容：{folder} 中已有一个网站。只有在你要求时才会替换它（命令行中用 --force）。"),
        InLanguage::Persian => format!(
            "چیزی نوشته نشد: در {folder} از پیش وبگاهی هست. تنها اگر بخواهید جایگزین می‌شود (در خط فرمان با \u{2066}--force\u{2069})."
        ),
    }
}
pub(crate) fn publish_why_no_folder(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!("Nothing was written: {folder} is no folder that Tine has made."),
        InLanguage::Chinese => format!("未写入任何内容：{folder} 不是 Tine 创建的文件夹。"),
        InLanguage::Persian => format!("چیزی نوشته نشد: {folder} پوشه‌ای نیست که Tine ساخته باشد."),
    }
}
pub(crate) fn publish_why_no_name(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was written: {folder} can't be made: its name is empty, or has a sign in it that no folder can have, such as “/”. Choose another name."
        ),
        InLanguage::Chinese => format!("未写入任何内容：无法创建 {folder}：名称为空，或含有文件夹名称不能使用的符号，例如“/”。请换一个名称。"),
        InLanguage::Persian => format!(
            "چیزی نوشته نشد: {folder} ساخته نمی‌شود: نامش خالی است، یا نشانه‌ای دارد که در نام هیچ پوشه‌ای نمی‌آید، مانند «/». نام دیگری برگزینید."
        ),
    }
}
pub(crate) fn publish_why_no_parent(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was written: there is no folder {folder}. Make it first, or choose another place."
        ),
        InLanguage::Chinese => format!("未写入任何内容：没有文件夹 {folder}。请先创建它，或换一个位置。"),
        InLanguage::Persian => format!(
            "چیزی نوشته نشد: پوشه‌ای به نام {folder} نیست. نخست آن را بسازید، یا جای دیگری برگزینید."
        ),
    }
}
pub(crate) fn publish_why_no_query_answer(language: InLanguage, why: &str) -> String {
    match language {
        InLanguage::English => format!("Nothing was published: {why}"),
        InLanguage::Chinese => format!("未发布任何内容：{why}"),
        InLanguage::Persian => format!("چیزی منتشر نشد: {why}"),
    }
}
pub(crate) fn publish_why_no_text(language: InLanguage, pages: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was published: the files of these pages are no text, or not in UTF-8, so nobody can tell whether they are private: {pages}. Mend them, or hide them with :hidden in logseq/config.edn."
        ),
        InLanguage::Chinese => format!(
            "未发布任何内容：以下页面的文件不是文本或不是 UTF-8，无法判断它们是否私密：{pages}。请修复这些文件，或在 logseq/config.edn 中用 :hidden 隐藏它们。"
        ),
        InLanguage::Persian => format!(
            "چیزی منتشر نشد: فایل‌های این صفحه‌ها متن نیستند یا UTF-8 نیستند، پس کسی نمی‌تواند بگوید خصوصی‌اند یا نه: {pages}. آن‌ها را درست کنید، یا با \u{2066}:hidden\u{2069} در \u{2066}logseq/config.edn\u{2069} پنهانشان کنید."
        ),
    }
}
pub(crate) fn publish_why_not_all_of_it(language: InLanguage) -> String {
    match language {
        InLanguage::English => "not all of the graph could be asked",
        InLanguage::Chinese => "无法查询整个图谱",
        InLanguage::Persian => "از همهٔ گراف نمی‌شد پرسید",
    }
    .into()
}
pub(crate) fn publish_why_not_ours(language: InLanguage, folder: &str, file: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was written: {folder} holds something that is not of this website: {file}. Choose another place or name."
        ),
        InLanguage::Chinese => format!("未写入任何内容：{folder} 中有不属于此网站的内容：{file}。请换一个位置或名称。"),
        InLanguage::Persian => format!(
            "چیزی نوشته نشد: {folder} چیزی دارد که از این وبگاه نیست: {file}. جا یا نام دیگری برگزینید."
        ),
    }
}
pub(crate) fn publish_why_not_read(language: InLanguage, pages: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was published: these files or folders can't be read, so it is not known whether they are private: {pages}"
        ),
        InLanguage::Chinese => format!("未发布任何内容：以下文件或文件夹无法读取，不知道它们是否私密：{pages}"),
        InLanguage::Persian => format!(
            "چیزی منتشر نشد: این فایل‌ها یا پوشه‌ها خوانده نمی‌شوند، پس دانسته نیست که خصوصی‌اند یا نه: {pages}"
        ),
    }
}
pub(crate) fn publish_why_nothing(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "No page is public, so nothing was published. Write “public:: true” into the first line of each page that may be read by others."
        }
        InLanguage::Chinese => "没有公开的页面，因此未发布任何内容。请在每个可供他人阅读的页面的第一行写上“public:: true”。",
        InLanguage::Persian => {
            "هیچ صفحه‌ای عمومی نیست، پس چیزی منتشر نشد. در سطر نخست هر صفحه‌ای که دیگران می‌توانند بخوانند «\u{2066}public:: true\u{2069}» بنویسید."
        }
    }
    .into()
}
pub(crate) fn publish_why_nothing_found(language: InLanguage) -> String {
    match language {
        InLanguage::English => "The query finds nothing, so nothing was published.",
        InLanguage::Chinese => "查询没有找到任何内容，因此未发布任何内容。",
        InLanguage::Persian => "پرس‌وجو چیزی نمی‌یابد، پس چیزی منتشر نشد.",
    }
    .into()
}
pub(crate) fn publish_why_nothing_private(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "Nothing was published: all pages that were asked for are marked as private, with “public:: false”."
        }
        InLanguage::Chinese => "未发布任何内容：要发布的页面都用“public:: false”标为私密。",
        InLanguage::Persian => {
            "چیزی منتشر نشد: همهٔ صفحه‌های خواسته‌شده با «\u{2066}public:: false\u{2069}» خصوصی نشان شده‌اند."
        }
    }
    .into()
}
pub(crate) fn publish_why_old_stays(language: InLanguage, folder: &str) -> String {
    match language {
        InLanguage::English => format!(
            "The new website stands, but what was there before could not all be taken away. It lies in {folder} now, with pages that you may have taken back since: delete that folder before you hand anything on."
        ),
        InLanguage::Chinese => format!("新网站已建好，但原有内容未能全部移除。它们现在位于 {folder}，其中可能有你此后已撤下的页面：把任何东西交给别人之前，请先删除该文件夹。"),
        InLanguage::Persian => format!(
            "وبگاه تازه ساخته شد، اما آنچه پیش‌تر آنجا بود همه برداشته نشد. اکنون در {folder} است، با صفحه‌هایی که شاید از آن پس پس گرفته باشید: پیش از آنکه چیزی را به کسی بدهید، آن پوشه را حذف کنید."
        ),
    }
}
pub(crate) fn publish_why_setting_unclear(language: InLanguage, entry: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was published: logseq/config.edn can't be understood ({entry}), so it is not known what is hidden or private. Mend it first."
        ),
        InLanguage::Chinese => format!("未发布任何内容：无法理解 logseq/config.edn（{entry}），不知道哪些内容被隐藏或是私密的。请先修复它。"),
        InLanguage::Persian => format!(
            "چیزی منتشر نشد: \u{2066}logseq/config.edn\u{2069} فهمیده نمی‌شود ({entry})، پس دانسته نیست چه چیزی پنهان یا خصوصی است. نخست آن را درست کنید."
        ),
    }
}
pub(crate) fn publish_why_settings_broken(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "Nothing was published: logseq/config.edn can't be read, so it is not known what is hidden and what is private. Mend it first."
        }
        InLanguage::Chinese => "未发布任何内容：无法读取 logseq/config.edn，不知道哪些内容被隐藏、哪些是私密的。请先修复它。",
        InLanguage::Persian => {
            "چیزی منتشر نشد: \u{2066}logseq/config.edn\u{2069} خوانده نمی‌شود، پس دانسته نیست چه چیزی پنهان و چه چیزی خصوصی است. نخست آن را درست کنید."
        }
    }
    .into()
}
pub(crate) fn publish_why_still_reading(language: InLanguage) -> String {
    match language {
        InLanguage::English => {
            "The graph is still being read, so not every private page is known yet. Try again in a moment."
        }
        InLanguage::Chinese => "图谱仍在读取中，还不能确定所有私密页面。请稍后重试。",
        InLanguage::Persian => {
            "گراف هنوز در حال خوانده شدن است و همهٔ صفحه‌های خصوصی هنوز شناخته نشده‌اند. کمی بعد دوباره تلاش کنید."
        }
    }
    .into()
}
pub(crate) fn publish_why_too_much(language: InLanguage, most: &str, file: &str, size: &str) -> String {
    match language {
        InLanguage::English => format!(
            "Nothing was written: the pictures and files that belong to these pages are larger than {most} MiB together. The largest is {file}, {size} MiB. If that is meant, allow more."
        ),
        InLanguage::Chinese => format!("未写入任何内容：这些页面的图片和文件合计超过 {most} MiB。最大的是 {file}，{size} MiB。如果确实要这样，请提高上限。"),
        InLanguage::Persian => format!(
            "چیزی نوشته نشد: تصویرها و فایل‌های این صفحه‌ها با هم از {most} مِبی‌بایت بزرگ‌ترند. بزرگ‌ترین {file} است، {size} مِبی‌بایت. اگر همین را می‌خواهید، سقف را بالاتر ببرید."
        ),
    }
}
pub(crate) fn queries_left_out_as_in_logseq(part: &str) -> String {
    format!("Not run, as in Logseq: {part}")
}
pub(crate) fn queries_left_out_asks_nothing(part: &str) -> String {
    format!("Nothing is chosen here, so it asks for nothing: {part}")
}
pub(crate) fn queries_left_out_in_groups(part: &str) -> String {
    format!("The groups are left out here, and each result stands once: {part}")
}
pub(crate) fn queries_left_out_not_built(part: &str) -> String {
    format!("Tine can't show this yet; the results are the same: {part}")
}
pub(crate) fn queries_left_out_switched_off(part: &str) -> String {
    format!("Switched off: {part}")
}
pub(crate) fn queries_not_run_does_not_fit(part: &str) -> String {
    format!("The query is not run, because this can't stand there: {part}")
}
pub(crate) fn queries_not_run_not_built(part: &str) -> String {
    format!("The query is not run, because Tine can't read this kind yet: {part}")
}
pub(crate) fn queries_not_run_not_known(part: &str) -> String {
    format!("The query is not run, because Tine does not know this: {part}")
}
pub(crate) fn queries_not_run_not_whole(part: &str) -> String {
    format!("The query is not run, because something is missing or not closed here: {part}")
}
pub(crate) fn queries_not_run_too_deep(part: &str) -> String {
    format!("The query is not run, because it is nested too deeply here: {part}")
}
pub(crate) fn read_only_breaks_tine(version: &str) -> String {
    format!("Tine {version} breaks down over its file, by a fault of its own")
}
pub(crate) fn read_only_cannot_read(why: &str) -> String {
    format!("its file can't be read ({why}). Tine tries again every few seconds")
}
pub(crate) fn read_only_file_of(page: &str) -> String {
    format!("its file belongs to {page}")
}
pub(crate) fn read_only_left_out() -> String {
    "its file would be left out of the graph: the settings (:hidden) hide such a file, or sync programs call their copies so".into()
}
pub(crate) fn read_only_merge_markers() -> String {
    "its file holds the marks of a merge".into()
}
pub(crate) fn read_only_no_settings() -> String {
    "the settings of the graph (logseq/config.edn) could not be read".into()
}
pub(crate) fn read_only_no_text() -> String {
    "its file is no text".into()
}
pub(crate) fn read_only_not_writable_back() -> String {
    "its file could not be written back as it is".into()
}
pub(crate) fn read_only_published() -> String {
    "this is a published website".into()
}
pub(crate) fn refused_breaks_tine(version: &str) -> String {
    format!("Tine {version} breaks down over that, by a fault of its own. Nothing was done.")
}
pub(crate) fn refused_called_off() -> String {
    "It was still waiting and was called off. Nothing was changed.".into()
}
pub(crate) fn refused_cannot_go_there() -> String {
    "The block can't go there.".into()
}
pub(crate) fn refused_cannot_join_links_to_both() -> String {
    "Links lead to both blocks, so they can't be joined.".into()
}
pub(crate) fn refused_cannot_join_not_only_words() -> String {
    "One of them is a query, an embed, a grid or a highlight, so they can't be joined.".into()
}
pub(crate) fn refused_cannot_join_only_one() -> String {
    "Select several blocks to join them.".into()
}
pub(crate) fn refused_cannot_join_property(property: &str) -> String {
    format!("Both blocks have {property}, so they can't be joined.")
}
pub(crate) fn refused_cannot_join_state() -> String {
    "Both blocks have a state, so they can't be joined.".into()
}
pub(crate) fn refused_cannot_log() -> String {
    "It could not be saved, so it was not done.".into()
}
pub(crate) fn refused_cannot_read(page: &str, why: &str) -> String {
    format!("The file of {page} can't be read: {why}")
}
pub(crate) fn refused_cannot_read_backup(why: &str) -> String {
    format!("The backup can't be used: {why} Nothing was changed.")
}
pub(crate) fn refused_cannot_write(file: &str) -> String {
    format!(
        "The file {file} can't be written, so nothing was changed. See that it is not write-protected and that its drive has room, then do it again."
    )
}
pub(crate) fn refused_cell_changed() -> String {
    "Somebody has changed this value meanwhile. Nothing was written.".into()
}
pub(crate) fn refused_cell_gone() -> String {
    "The block of this row is gone. Nothing was written.".into()
}
pub(crate) fn refused_cell_in_sentence() -> String {
    "One of the tags stands inside a sentence. Change it there. Nothing was written.".into()
}
pub(crate) fn refused_cell_no_priority() -> String {
    "A priority is A, B or C. Nothing was written.".into()
}
pub(crate) fn refused_cell_no_state() -> String {
    "That is no state of a task, such as TODO or DONE. Nothing was written.".into()
}
pub(crate) fn refused_cell_only_shown() -> String {
    "This is only shown here and can't be written. Nothing was written.".into()
}
pub(crate) fn refused_cell_reads_otherwise() -> String {
    "The file would say something else then. Nothing was written.".into()
}
pub(crate) fn refused_cell_two_values() -> String {
    "One block stands there twice and was to say two things. Nothing was written.".into()
}
pub(crate) fn refused_changed_by_others() -> String {
    "Others have changed that since, so it can't be undone.".into()
}
pub(crate) fn refused_changed_since() -> String {
    "It was changed since you saw it. Nothing was done.".into()
}
pub(crate) fn refused_column_cannot_be() -> String {
    "No property can be called so: the line would say something else. Nothing was renamed.".into()
}
pub(crate) fn refused_column_is_named() -> String {
    "This table has a column or a formula of this name already. Nothing was renamed.".into()
}
pub(crate) fn refused_column_is_used(page: &str) -> String {
    format!("A row on “{page}” has this property already. Nothing was renamed.")
}
pub(crate) fn refused_column_not_in_formula() -> String {
    "A formula or the filter of this table uses the column, and this name can't stand there. Nothing was renamed.".into()
}
pub(crate) fn refused_column_not_in_query() -> String {
    "The query of this table uses the column, and this name can't stand there. Nothing was renamed.".into()
}
pub(crate) fn refused_column_of_programs() -> String {
    "Logseq or Tine gives this name a meaning of its own. Nothing was renamed.".into()
}
pub(crate) fn refused_days_keep_their_names() -> String {
    "A day is called by its date, and no other page can be.".into()
}
pub(crate) fn refused_does_not_read_back() -> String {
    "A code block is not closed, so the file would not say the same. Nothing was done.".into()
}
pub(crate) fn refused_empty_template(name: &str) -> String {
    format!("Nothing stands under the template {name}, and only that would be inserted.")
}
pub(crate) fn refused_is_referred_to() -> String {
    "Links lead to this block by its id, so the id stays.".into()
}
pub(crate) fn refused_leads_nowhere() -> String {
    "The block that this reference leads to is gone.".into()
}
pub(crate) fn refused_name_is_alias() -> String {
    "Another page has that name as an alias. Nothing was changed.".into()
}
pub(crate) fn refused_name_is_linked_one() -> String {
    "1 link uses that name already and would lead to this page then. Nothing was changed yet.".into()
}
pub(crate) fn refused_name_is_linked_other(n: &str) -> String {
    format!("{n} links use that name already and would lead to this page then. Nothing was changed yet.")
}
pub(crate) fn refused_name_is_taken() -> String {
    "There is a page with that name already. Nothing was changed.".into()
}
pub(crate) fn refused_name_left_out() -> String {
    "Tine leaves out files of that name: the settings of the graph hide them, or sync programs call their copies so. Nothing was changed.".into()
}
pub(crate) fn refused_newer_step(page: &str) -> String {
    format!("That step reaches {page}, where something newer was done. Undo that first.")
}
pub(crate) fn refused_no_answer() -> String {
    "The file does not answer. Nothing was changed.".into()
}
pub(crate) fn refused_no_backup(why: &str) -> String {
    format!("No backup could be made before it ({why}). Nothing was changed.")
}
pub(crate) fn refused_no_date() -> String {
    "That is no date, such as 2026-12-10, 2026-12-10 14:00 or 2026-12-10 +1w. Nothing was changed.".into()
}
pub(crate) fn refused_no_day() -> String {
    "This page is no day of the journal.".into()
}
pub(crate) fn refused_no_file() -> String {
    "The page has no file any more. Nothing was done.".into()
}
pub(crate) fn refused_no_free_id() -> String {
    "That can not be the id of a block, or another block has it. Nothing was changed.".into()
}
pub(crate) fn refused_no_heading() -> String {
    "What begins with code, a table or a quote can't be a heading. Nothing was changed.".into()
}
pub(crate) fn refused_no_name() -> String {
    "It needs a name.".into()
}
pub(crate) fn refused_no_next_time() -> String {
    "The date of this task repeats, but the next one would lie beyond the year 9999. Nothing was changed: change its date or its repetition first.".into()
}
pub(crate) fn refused_no_old_text() -> String {
    "That backup has no text for this page that could be written back as it was. Nothing was changed.".into()
}
pub(crate) fn refused_no_template(name: &str) -> String {
    format!("There is no template named {name}, or none any more. Nothing was inserted.")
}
pub(crate) fn refused_not_allowed() -> String {
    "This plugin may not change that. Nothing was changed.".into()
}
pub(crate) fn refused_not_as_asked() -> String {
    "The page is called otherwise by now, or a second file has its name, too. Nothing was deleted.".into()
}
pub(crate) fn refused_not_kept() -> String {
    "That text is no longer kept: it was put back or forgotten.".into()
}
pub(crate) fn refused_not_known() -> String {
    "Tine no longer knows whether that was done. Please look.".into()
}
pub(crate) fn refused_not_whole() -> String {
    "A quote or a bracket of the query is not closed, so it can't stand on a page. Nothing was done.".into()
}
pub(crate) fn refused_not_yet() -> String {
    "Tine can't do that yet.".into()
}
pub(crate) fn refused_nothing_above() -> String {
    "There is nothing above it.".into()
}
pub(crate) fn refused_nothing_to_redo() -> String {
    "There is nothing to redo.".into()
}
pub(crate) fn refused_nothing_to_redo_here() -> String {
    "There is nothing to redo on this page.".into()
}
pub(crate) fn refused_nothing_to_undo() -> String {
    "There is nothing more to undo. What a page said before may stand in its older versions.".into()
}
pub(crate) fn refused_nothing_to_undo_here() -> String {
    "There is nothing more to undo on this page. What it said before may stand in its older versions.".into()
}
pub(crate) fn refused_only_capitals_differ() -> String {
    "Tine can't change only the capitals or accents of a name yet. Nothing was changed.".into()
}
pub(crate) fn refused_other_syntax() -> String {
    "One of the two pages is in Markdown and the other in Org, so they can't be merged. Nothing was changed.".into()
}
pub(crate) fn refused_over_properties() -> String {
    "The properties of the page stay at its head, with nothing above or under them.".into()
}
pub(crate) fn refused_page_changed_since() -> String {
    "The page was changed since you saw it. Nothing was done.".into()
}
pub(crate) fn refused_place_is_gone(files: &str) -> String {
    format!(
        "The place you put a file into has gone from your notes meanwhile. The file is in {files}, and nothing links to it."
    )
}
pub(crate) fn refused_read_only(why: &str) -> String {
    format!("The page can only be read: {why}.")
}
pub(crate) fn refused_renames_page() -> String {
    "That would give the page another name, and its links would not follow. Rename the page instead.".into()
}
pub(crate) fn refused_says_otherwise_there(words: &str) -> String {
    format!(
        "The other page is written in another format, and there “{words}” would become other blocks or lose lines from sight. Nothing was done."
    )
}
pub(crate) fn refused_settings_broken() -> String {
    "The settings of the graph (logseq/config.edn) can't be read just now. Nothing was changed.".into()
}
pub(crate) fn refused_socket_path() -> String {
    "The socket path is too long. Set XDG_RUNTIME_DIR to a shorter private directory path.".into()
}
pub(crate) fn refused_step_is_gone() -> String {
    "That can't be undone any more.".into()
}
pub(crate) fn refused_taken_back() -> String {
    "What this plugin was asked for has been taken back, so it changed nothing more.".into()
}
pub(crate) fn refused_template_is_taken(name: &str, page: &str) -> String {
    format!("There is a template named {name} already, on the page “{page}”. Nothing was changed.")
}
pub(crate) fn refused_title_is_taken(name: &str, old: &str) -> String {
    format!(
        "Another page is called “{name}” already. Links, the file and the pages under it keep the name “{old}” until this page has a title of its own."
    )
}
pub(crate) fn refused_too_large() -> String {
    "That is too large, or nested too deeply. Nothing was inserted.".into()
}
pub(crate) fn refused_undone_later(page: &str) -> String {
    format!("That step reaches {page}, where something else was undone after it. Redo that first.")
}
pub(crate) fn refused_window_owes() -> String {
    "A window of Tine does not say what was typed there last. Nothing was changed.".into()
}
pub(crate) fn refused_would_be_of_page() -> String {
    "The block would become the properties of the page, so it was not done.".into()
}
pub(crate) fn tray_menu_hide(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Hide Tine",
        InLanguage::Chinese => "Hide Tine",
        InLanguage::Persian => "Hide Tine",
    }
    .into()
}
pub(crate) fn tray_menu_quit(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Quit Tine",
        InLanguage::Chinese => "Quit Tine",
        InLanguage::Persian => "Quit Tine",
    }
    .into()
}
pub(crate) fn tray_menu_show(language: InLanguage) -> String {
    match language {
        InLanguage::English => "Show Tine",
        InLanguage::Chinese => "Show Tine",
        InLanguage::Persian => "Show Tine",
    }
    .into()
}
#[rustfmt::skip]
pub(crate) fn of_site(language: InLanguage, key: &str) -> &'static str {
    let words = match key {
        "block.empty" => ["(empty)", "（空）", "(خالی)"],
        "box.caution" => ["Caution", "注意", "احتیاط"],
        "box.center" => ["Centered", "居中", "وسط‌چین"],
        "box.example" => ["Example", "示例", "مثال"],
        "box.important" => ["Important", "重要", "مهم"],
        "box.note" => ["Note", "备注", "یادداشت"],
        "box.pinned" => ["Pinned", "置顶", "سنجاق‌شده"],
        "box.quote" => ["Quote", "引文", "نقل‌قول"],
        "box.tip" => ["Tip", "提示", "نکته"],
        "box.verse" => ["Verse", "诗行", "شعر"],
        "box.warning" => ["Warning", "警告", "هشدار"],
        "computed.off" => ["Filter off. {reason}", "筛选已关闭。{reason}", "پالایه خاموش است. {reason}"],
        "field.Deadline" => ["Deadline", "截止日期", "مهلت"],
        "field.Due" => ["Due", "到期", "سررسید"],
        "field.Page" => ["Page", "页面", "صفحه"],
        "field.Priority" => ["Priority", "优先级", "اولویت"],
        "field.Scheduled" => ["Scheduled", "计划日期", "زمان‌بندی"],
        "field.State" => ["State", "状态", "وضعیت"],
        "field.Tags" => ["Tags", "标签", "برچسب‌ها"],
        "field.Title" => ["Text", "文本", "متن"],
        "print.label.noResults" => ["No results", "无结果", "بدون نتیجه"],
        "queries.LeftOut.AsInLogseq" => ["Not run, as in Logseq: {part}", "未运行（与 Logseq 一致）：{part}", "اجرا نشد، همانند Logseq: {part}"],
        "queries.LeftOut.AsksNothing" => ["Nothing is chosen here, so it asks for nothing: {part}", "此处未选定任何条件，不匹配内容：{part}", "شرطی انتخاب نشده، بنابراین چیزی نمی‌خواهد: {part}"],
        "queries.LeftOut.InGroups" => ["The groups are left out here, and each result stands once: {part}", "此处忽略分组，每条结果只显示一次：{part}", "گروه‌ها اینجا نادیده گرفته شده‌اند و هر نتیجه یک بار می‌آید: {part}"],
        "queries.LeftOut.NotBuilt" => ["Tine can't show this yet; the results are the same: {part}", "Tine 暂不支持显示此项，结果不受影响：{part}", "Tine هنوز نمی‌تواند این را نمایش دهد؛ نتایج همان‌اند: {part}"],
        "queries.LeftOut.SwitchedOff" => ["Switched off: {part}", "已关闭：{part}", "خاموش است: {part}"],
        "queries.NotRun.DoesNotFit" => ["The query is not run, because this can't stand there: {part}", "查询未运行，此处语法位置不合法：{part}", "پرس‌وجو اجرا نشد، چون این بخش اینجا نمی‌گنجد: {part}"],
        "queries.NotRun.NotBuilt" => ["The query is not run, because Tine can't read this kind yet: {part}", "查询未运行，Tine 暂不支持读取此类查询：{part}", "پرس‌وجو اجرا نشد، چون Tine هنوز این نوع را نمی‌خواند: {part}"],
        "queries.NotRun.NotKnown" => ["The query is not run, because Tine does not know this: {part}", "查询未运行，Tine 不认识此语法：{part}", "پرس‌وجو اجرا نشد، چون Tine این را نمی‌شناسد: {part}"],
        "queries.NotRun.NotWhole" => ["The query is not run, because something is missing or not closed here: {part}", "查询未运行，此处缺少内容或括号未闭合：{part}", "پرس‌وجو اجرا نشد، چون بخشی ناقص یا پرانتزی باز مانده است: {part}"],
        "queries.NotRun.TooDeep" => ["The query is not run, because it is nested too deeply here: {part}", "查询未运行，此处嵌套层级过深：{part}", "پرس‌وجو اجرا نشد، چون تودرتویی آن بیش از حد است: {part}"],
        "query.count.one" => ["1 result", "1 条结果", "۱ نتیجه"],
        "query.count.other" => ["{n} results", "{n} 条结果", "{n} نتیجه"],
        "query.empty" => ["Add a condition with “Build query” or write one with “Edit”.", "请用“构建查询”添加条件，或用“编辑”写下条件。", "با «ساختن پرس‌وجو» شرطی اضافه کنید یا با «ویرایش» آن را بنویسید."],
        "query.sampled" => ["{n} of {of} results, by chance", "随机抽样 {n} / {of} 条结果", "{n} از {of} نتیجه، به‌تصادف"],
        "query.title" => ["Query", "查询", "پرس‌وجو"],
        "reference.isGone" => ["this block is gone", "此块已不存在", "این بلوک دیگر وجود ندارد"],
        "seek.ofBlocks" => ["Blocks", "块", "بلوک‌ها"],
        "seek.ofPages" => ["Pages", "页面", "صفحه‌ها"],
        "site.answerThere" => ["Answer on the plain page", "答案见普通页面", "پاسخ در صفحهٔ ساده"],
        "site.favourites" => ["Favorites", "收藏", "علاقه‌مندی‌ها"],
        "site.journals" => ["Journals", "日志", "روزنگار"],
        "site.linksBack" => ["Links to this page", "链接到此页的内容", "پیوندها به این صفحه"],
        "site.live" => ["Open with search and folding", "打开可搜索、可折叠的版本", "باز کردن با جست‌وجو و تا کردن"],
        "site.liveWaits" => ["This opens once it has loaded. It needs JavaScript and a web server; from a folder on your computer, read the plain pages.", "加载完成后即会打开。这需要 JavaScript 和网络服务器；若从本机文件夹打开，请阅读普通页面。", "پس از بارگذاری باز می‌شود. به جاوااسکریپت و یک وب‌سرور نیاز دارد؛ اگر از پوشه‌ای در رایانهٔ خود می‌خوانید، صفحه‌های ساده را بخوانید."],
        "site.pages" => ["Pages", "页面", "صفحه‌ها"],
        "site.plain" => ["Plain pages", "普通页面", "صفحه‌های ساده"],
        "site.query" => ["Found by this query", "由此查询找到", "یافته‌شده با این پرس‌وجو"],
        "site.tooLarge" => ["This page brings in too much from others to be shown here.", "此页面从其他页面引入的内容过多，无法在此显示。", "این صفحه از صفحه‌های دیگر بیش از آن می‌آورد که اینجا نشان داده شود."],
        "take.label.comment" => ["Comment", "批注", "یادداشت حاشیه"],
        "take.label.cutQueries" => ["Not all queries of a block were answered", "块中的查询未全部执行", "به همهٔ پرس‌وجوهای یک بلوک پاسخ داده نشد"],
        "take.label.cutShort" => ["Cut short — too large", "已截断——过大", "کوتاه شد — بیش از حد بزرگ"],
        "take.label.cycle" => ["Circular reference stopped", "已停止循环引用", "ارجاع دوری متوقف شد"],
        "take.label.largeBlock" => ["Very large block kept as plain text", "超大块按纯文本保留", "بلوک بسیار بزرگ به‌صورت متن ساده ماند"],
        "take.label.missing" => ["Missing reference", "引用缺失", "ارجاع گمشده"],
        "take.label.notCounted" => ["not counted: {n}", "未计入：{n}", "شمرده نشد: {n}"],
        "take.label.notRead" => ["Some pages could not be read, so something may be missing", "部分页面无法读取，内容可能有缺", "برخی صفحه‌ها خوانده نشد، پس شاید چیزی کم باشد"],
        "take.label.queryNotRun" => ["Query could not run", "查询无法运行", "پرس‌وجو اجرا نشد"],
        "take.label.resolved" => ["resolved", "已解决", "حل‌شده"],
        "worked.hours" => ["{n} h", "{n} 小时", "{n} ساعت"],
        "worked.minutes" => ["{n} min", "{n} 分钟", "{n} دقیقه"],
        _ => unreachable!("no such words: {key}"),
    };
    words[language as usize]
}
