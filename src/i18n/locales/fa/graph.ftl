graph-retry = تلاش دوباره
graph-restart-tine = راه‌اندازی دوبارهٔ Tine
graph-this-graph-s-assets-folder-points-outside-the = پوشهٔ پیوست‌های این گراف به بیرون از گراف اشاره می‌کند:{ "\u000A" }{ "\u000A" }{ $assetsDirectory }{ "\u000A" }{ "\u000A" }Tine اجازه داشته باشد پیوست‌ها را در این پوشه بخواند و بنویسد؟ این اجازه فقط روی همین دستگاه ذخیره می‌شود.
graph-allow-external-assets-directory = اجازهٔ پوشهٔ پیوست بیرونی؟
graph-graph-not-opened-its-external-assets-directory = گراف باز نشد: پوشهٔ پیوست بیرونی آن تأیید نشد ({ $assetsDirectory }).
graph-some-pages-couldn-t-be-saved-resolve = برخی صفحه‌ها ذخیره نشدند؛ پیش از تغییر گراف، تعارض‌ها را حل کنید.
graph-switch-refused-pages = { $more ->
    [0] تغییرات این صفحه‌ها ذخیره نشده است، پس گراف عوض نشد: { $pages }.
   *[other] تغییرات این صفحه‌ها ذخیره نشده است، پس گراف عوض نشد: { $pages }، و { $more } صفحهٔ دیگر.
    }
graph-couldn-t-prepare-the-icloud-graph = گراف iCloud آماده نشد. ({ $error })
graph-tineoutline-can-only-open-folders-inside-on = TineOutline فقط می‌تواند پوشه‌های درون On My iPhone → TineOutline یا iCloud Drive → TineOutline را باز کند.
graph-pdf-changes-couldn-t-be-saved-the = تغییرات PDF ذخیره نشد؛ گراف کنونی همچنان باز است.
graph-a-rename-is-still-running-switch = تغییر نامی هنوز در جریان است؛ پس از پایان آن گراف را عوض کنید.
graph-waiting-for-tine-to-finish-saving = منتظر پایان ذخیرهٔ «{ $saving }» پیش از باز کردن این گراف…
graph-recovered-unsaved-edits-on-page-s-tine = { $more ->
    [0] ویرایش‌های ذخیره‌نشدهٔ { $count } صفحه بازیابی شد و Tine در حال ذخیرهٔ آن‌هاست: { $pages }.
   *[other] ویرایش‌های ذخیره‌نشدهٔ { $count } صفحه بازیابی شد و Tine در حال ذخیرهٔ آن‌هاست: { $pages }، و { $more } صفحهٔ دیگر.
    }
graph-page-s-still-have-edits-that-are = { $count } صفحه هنوز ویرایش‌هایی دارد که روی دیسک نیست؛ Tine به ذخیرهٔ آن‌ها ادامه می‌دهد: { $pages }.
graph-tine-left-unreadable-crash-recovery-file-s-in-place = Tine { $count } فایل بازیابی خرابی ناخوانا را سر جایش گذاشت: { $files }.
graph-crash-recovery-is-off-for-this-graph = بازیابی پس از خرابی برای این گراف خاموش است: { $unavailable }. ویرایش‌ها همچنان ذخیره می‌شوند.
graph-crash-recovery-is-on-again = بازیابی پس از خرابی دوباره روشن است.
graph-crash-recovery-is-still-off = بازیابی پس از خرابی هنوز خاموش است: { $error }.
graph-crash-recovery-copies-from-an-older-tine-are = نسخه‌های بازیابی از Tine قدیمی‌تر دست‌نخورده در { $file } نگه داشته شده‌اند.
graph-typed-title-not-applied = «{ $page }» بیرون از Tine تغییر کرد، پیش از آنکه عنوانی که آنجا تایپ کرده بودید، «{ $title }»، نام آن را عوض کند. نامش همان می‌ماند؛ اگر هنوز آن را می‌خواهید، عنوان را دوباره تایپ کنید.
graph-page-already-exists-merge-into = صفحهٔ «{ $to }» از قبل هست. «{ $from }» در آن ادغام شود؟
graph-couldn-t-open-the-folder-picker = انتخابگر پوشهٔ { $platform } باز نشد. ({ $error })
graph-tine-needs-a-folder-on-the-device-s = Tine به پوشه‌ای روی حافظهٔ خود دستگاه نیاز دارد. این پوشهٔ ارائه‌دهنده مستقیماً باز نمی‌شود. از امکان همگام‌سازی با پوشهٔ محلی ارائه‌دهنده استفاده کنید و همان پوشهٔ محلی را در باز کردن گراف انتخاب کنید.
graph-grant-all-files-access-for-tine-then = { $setting ->
    [storage] Tine به مجوز حافظه (Storage) نیاز دارد. آن را در تنظیمات Android، بخش برنامه‌ها ← Tine ← مجوزها، بدهید و دوباره امتحان کنید.
   *[all-files] مجوز "All files access" را به Tine بدهید و دوباره باز کردن را بزنید.
    }
graph-new-graph-folder-removed-with-app = { $purpose ->
    [move] چیزی جابه‌جا نشد.
   *[create] چیزی ساخته نشد.
    } وقتی برنامه‌ای که این پوشه متعلق به آن است حذف شود، Android پوشه را هم پاک می‌کند. پوشهٔ دیگری انتخاب کنید، مثلاً Documents یا یک پوشهٔ تازه.
graph-choose-a-folder-inside-on-my-iphone = پوشه‌ای درون On My iPhone → TineOutline یا iCloud Drive → TineOutline انتخاب کنید. پوشه‌های برنامه‌های دیگر و ارائه‌دهندگان Files هنوز پشتیبانی نمی‌شوند.
graph-couldn-t-prepare-the-icloud-location = مکان iCloud آماده نشد. ({ $error })
graph-tineoutline-can-only-create-graphs-inside-on = TineOutline فقط می‌تواند گراف را درون On My iPhone → TineOutline یا iCloud Drive → TineOutline بسازد.
graph-couldn-t-create-the-graph = { $graphState ->
    [open] گراف ساخته نشد. گراف کنونی همچنان باز است. ({ $error })
   *[none] گراف ساخته نشد. ({ $error })
    }
graph-open-graph = باز کردن گراف
graph-created-the-graph-at-but-couldn-t = گراف در { $root } ساخته شد، اما باز نشد. ({ $detail })
graph-created-the-graph-at-but-it = گراف در { $root } ساخته شد، اما باز نشد. می‌توانید این پوشه را دوباره باز کنید.
graph-created-the-graph-at-and-focused-its = گراف در { $root } ساخته شد و پنجرهٔ موجود آن فعال شد.
graph-created-the-graph-at-it-is = گراف در { $root } ساخته شد. از قبل باز است.
graph-created-and-opened-the-graph-at = گراف در { $root } ساخته و باز شد.
root-recovery-notice = ویرایش‌های ذخیره‌نشده از { $location } هنوز روی این دستگاه هستند. گراف شاید جابه‌جا شده یا در دسترس نباشد (مثلاً درایو جداشده). فقط اگر این ویرایش‌ها متعلق به این گراف‌اند بازیابی کنید.
owner-protection-title = محافظت تک‌نویسنده و خط فرمان در دسترس نیستند
owner-protection-editable = می‌توانید به ویرایش ادامه دهید. فرایند دیگری از Tine هم ممکن است در این گراف بنویسد. Tine هر چند ثانیه محافظت را دوباره امتحان می‌کند.
owner-protection-reason-namespace = Tine نمی‌تواند از پوشهٔ هماهنگی خصوصی این حساب استفاده کند.
owner-protection-reason-permissions = پوشهٔ هماهنگی این حساب به حساب‌های دیگر دسترسی می‌دهد، پس Tine از آن استفاده نمی‌کند.
owner-protection-reason-lock = Tine نمی‌تواند فایل هماهنگی این گراف را قفل کند.
owner-protection-reason-handover = Tine هنوز نتوانسته مالکیت را از فرایند دیگر بگیرد.
owner-protection-fix-permissions = «اصلاح مجوزها» پوشه را خصوصی می‌کند، بدون جایگزین کردن فایل‌های قفل.
owner-protection-fix-flatpak = با فرمان زیر به این Flatpak دسترسی به پوشهٔ هماهنگی بدهید، سپس Tine را دوباره راه بیندازید و «تلاش فوری» را انتخاب کنید.
owner-protection-fix-access = برنامه‌های دیگر Tine را ببندید و هر فرایند tine serve را متوقف کنید. با فرمان زیر پوشه را بررسی کنید. از مدیر سیستم بخواهید پوشه‌های وضعیت گمشده را با حالت 0700 بسازد و این پوشهٔ هماهنگی را پوشه‌ای واقعی متعلق به حساب شما با حالت 0700 کند. فایل‌های قفل را حذف یا جایگزین نکنید. سپس «تلاش فوری» را انتخاب کنید.
owner-protection-fix-windows-access = برنامه‌های دیگر Tine را ببندید و هر فرایند tine serve را متوقف کنید. فرمان زیر را اجرا کنید تا پوشهٔ هماهنگی انتخاب شود. در Properties → Security → Advanced، ارث‌بری را غیرفعال کنید و فقط به حساب خود، SYSTEM و Administrators دسترسی دهید. پوشه نباید پیوند باشد. فایل‌های قفل موجود را نگه دارید، سپس «تلاش فوری» را انتخاب کنید.
owner-protection-repair = اصلاح مجوزها
owner-protection-retry = تلاش فوری
owner-protection-copy-command = کپی فرمان
owner-protection-copy-details = کپی جزئیات عیب‌یابی
owner-protection-details = جزئیات
owner-protection-status-failed = بررسی محافظت ممکن نشد. آخرین هشدار حفظ می‌شود؛ «تلاش فوری» را امتحان کنید.
owner-protection-retry-failed = تلاش دوبارهٔ محافظت ممکن نشد. دسترسی پوشه را بررسی کنید و دوباره امتحان کنید.
owner-protection-copy-failed = کپی نشد. متن را در جزئیات انتخاب کنید و دستی کپی کنید.
root-recovery-recover = بازیابی در این گراف
root-recovery-not-now = الان نه
root-recovery-current-unsaved = ابتدا ویرایش‌های ذخیره‌نشدهٔ این گراف را ذخیره یا حل کنید.
root-recovery-failed = ویرایش‌های ذخیره‌نشده بازیابی نشدند: { $error }
root-moved-notice = پوشهٔ گراف هنگام باز بودن جابه‌جا، جایگزین یا جدا شد. ویرایش‌های ذخیره‌نشده روی این دستگاه نگه داشته شده‌اند. این پنجره را ببندید و گراف را از مکان جدیدش باز کنید، یا درایو را وصل کنید و دوباره باز کنید.
backup-old-location = زمانی ساخته شد که گراف در { $path } بود. آن گراف شاید جابه‌جا شده یا در دسترس نباشد (مثلاً درایو جداشده).
backup-delete-old = حذف پشتیبان‌های این مکان
backup-delete-old-confirm = پشتیبان‌هایی که وقتی گراف در { $path } بود ساخته شده‌اند حذف شوند؟ گراف شاید جابه‌جا شده یا در دسترس نباشد (مثلاً درایو جداشده). این‌ها شاید تنها پشتیبان‌های گرافی روی درایو جداشده باشند. این کار آن نسخه‌های لحظه‌ای محلی را از این دستگاه حذف می‌کند.
backup-delete-old-failed = پشتیبان‌های این مکان حذف نشدند: { $error }
root-recovery-owner-held = این ویرایش‌های ذخیره‌نشده هنوز در اختیار پنجره یا فرایند دیگری از Tine یا میزبانی است که ذخیره‌اش را تمام می‌کند. آن گراف را ببندید، صبر کنید تمام شود و دوباره امتحان کنید.
root-recovery-unavailable = این ویرایش‌های ذخیره‌نشده دیگر در بازیابی دستگاه در دسترس نیستند. برای بررسی دوباره گراف را باز کنید.
root-recovery-lock-unavailable = Tine نتوانست این گراف را برای بازیابی رزرو کند. گراف را ببندید و دوباره باز کنید و دوباره امتحان کنید.
root-recovery-moved-durability-unwitnessed = ویرایش‌های ذخیره‌نشده به این گراف منتقل شدند، اما Tine نتوانست ماندگاری انتقال را تأیید کند. این پنجره را باز نگه دارید و پیش از بستن Tine ویرایش‌های بازیابی‌شده را بررسی کنید.
graph-open-other-app = این گراف در پنجرهٔ دیگری از Tine باز است.
root-moved-draft-error = پوشهٔ گراف جابه‌جا، جایگزین یا جدا شد و نسخهٔ بازیابی آن نوشته نشد. این پنجره را باز نگه دارید و متن ذخیره‌نشده را تا درست شدن حافظهٔ دستگاه کپی کنید.
graph-new-graph-folder-unusable = Tine نمی‌تواند از پوشهٔ Documents استفاده کند. پوشهٔ دیگری انتخاب کنید. ({ $error })
graph-home-notice = { $place ->
    [shared] این گراف در پوشه‌ای است که به یک برنامه تعلق دارد. با حذف آن برنامه، Android گراف را هم پاک می‌کند. می‌توانید آن را به یک پوشهٔ معمولی، مثلاً Documents، ببرید.
   *[app] این گراف در حافظهٔ برنامهٔ Tine است. با حذف Tine، Android آن را پاک می‌کند و برنامهٔ دیگری مانند Syncthing نمی‌تواند آن را همگام کند. می‌توانید آن را به یک پوشهٔ معمولی، مثلاً Documents، ببرید.
    }
graph-home-move = جابه‌جایی گراف…
graph-home-old-copy = گراف به اینجا آمده است. نسخهٔ قدیمی هنوز در { $path } است.
graph-home-old-left = حذف نسخهٔ قدیمی یک گراف نیمه‌کاره ماند. باقی‌ماندهٔ آن در { $path } است. فایل‌هایی در آنجا کم است، پس از آن به‌عنوان گراف استفاده نکنید.
graph-home-delete-old = حذف نسخهٔ قدیمی
graph-home-delete-old-confirm = نسخهٔ قدیمی در { $path } برای همیشه حذف شود؟ گرافی که باز است دست نمی‌خورد.
graph-home-old-deleted = نسخهٔ قدیمی حذف شد.
graph-home-old-changed = نسخهٔ قدیمی حذف نشد: پس از جابه‌جایی چیزی در { $path } اضافه یا عوض شده است و شاید در گراف باز نباشد. نخست با یک مدیر فایل آنجا را ببینید.
graph-home-left-kept = باقی‌مانده در { $path } حذف نشد: شاید چیزی در آن باشد که در گراف باز نیست. نخست با یک مدیر فایل آنجا را ببینید.
graph-home-delete-old-failed = نسخهٔ قدیمی کامل حذف نشد: { $error }
graph-move-confirm = این گراف به { $path } برود؟ Tine همهٔ فایل‌ها را کپی و بررسی می‌کند و گراف را در آنجا باز می‌کند. نسخهٔ قدیمی تا وقتی خودتان حذفش نکنید می‌ماند. تا پایان کار Tine را باز نگه دارید.
graph-move-running = گراف به { $path } می‌رود. Tine را باز نگه دارید…
graph-move-done = گراف اکنون در { $path } است. نسخهٔ قدیمی هنوز روی این دستگاه است. می‌توانید آن را همین حالا یا بعداً در تنظیمات ← گراف حذف کنید.
graph-move-stopped = گراف جابه‌جا نشد و Tine اکنون نمی‌تواند دوباره بازش کند. یادداشت‌های شما ذخیره شده‌اند، ولی تا Tine دوباره اجرا نشود نمی‌توانید بنویسید. کمی فضا روی این دستگاه خالی کنید، سپس Tine را ببندید و دوباره باز کنید. ({ $error })
graph-move-refused = { $reason ->
    [unsaved] گراف جابه‌جا نشد: تغییرات این صفحه‌ها ذخیره نشده است: { $detail }.
    [unsaved-unknown] گراف جابه‌جا نشد: بعضی تغییرات هنوز ذخیره نشده‌اند. دوباره امتحان کنید.
    [occupied] گراف جابه‌جا نشد: { $detail } از قبل وجود دارد یا درون خود گراف است. پوشهٔ دیگری انتخاب کنید.
    [not-a-file] گراف جابه‌جا نشد: { $detail } پیوند یا فایل ویژه است و Tine نمی‌تواند آن را کپی کند.
    [same-name] گراف جابه‌جا نشد: پوشهٔ تازه نمی‌تواند { $detail } را کنار فایلی نگه دارد که نامش فقط در بزرگی و کوچکی حروف فرق دارد.
    [disk-full] گراف جابه‌جا نشد: فضای خالی کافی نیست.
    [not-opened] گراف جابه‌جا نشد: Tine نتوانست به نسخهٔ تازه برود؛ آن نسخه در { $detail } می‌ماند.
   *[failed] گراف جابه‌جا نشد. ({ $detail })
    }
