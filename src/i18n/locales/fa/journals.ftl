journal-sections-customize = سفارشی‌سازی بخش‌های امروز…
journal-sections-explanation = این صفحه تعیین می‌کند چه چیزی همراه روزنوشت امروز نمایش داده شود: بلوک‌های پرس‌وجو، دستور کار، { "{{upcoming}}" }.
journal-sections-create-failed = صفحهٔ «{ $page }» ساخته نشد: { $error }
journal-sections-ambiguous = چند صفحه با tine.journal-sections مشخص شده‌اند؛ از «{ $page }» استفاده می‌شود. موارد دیگر: { $others }.
journal-config-diagnostic = config.edn: { $message }
journal-title-format-refused =
    { $reason ->
        [missing-year] قالب عنوان روزنوشت در config.edn سال ندارد.
        [short-year] قالب عنوان روزنوشت در config.edn فقط سال دورقمی دارد.
        [missing-month-or-day] در قالب عنوان روزنوشت در config.edn، ماه یا روز ماه وجود ندارد.
       *[ambiguous-day] عنوان‌های ساخته‌شده با قالب روزنوشت در config.edn یک روز مشخص را نشان نمی‌دهند.
    } Tine از { $format } استفاده می‌کند.
journal-query-error = { $title }: { $error }
journal-query-untitled = پرس‌وجو
journal-agenda-title = زمان‌بندی‌شده و مهلت‌دار
settings-sections-page = بخش‌های امروز در صفحهٔ «{ $page }» تعریف شده‌اند. پرس‌وجوی دستور کار را آنجا ویرایش کنید.
settings-sections-open = باز کردن صفحه
journals-prose-tasks-today = { NUMBER($count, useGrouping: 0) } وظیفه برای امروز
journals-prose-in-progress = { NUMBER($count, useGrouping: 0) } در حال انجام
journals-prose-task-summary = { $tasks }، { $progress }
