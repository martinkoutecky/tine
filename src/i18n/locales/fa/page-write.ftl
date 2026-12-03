page-write-busy = Tine هنوز در حال تکمیل تغییر دیگری در { $scope ->
    [graph] گراف
    [page] «{ $page }»
   *[pages] این صفحه‌ها
    } است{ $operation ->
    [unnamed] { "" }
   *[named] ، بنابراین { $operation ->
        [rename] تغییر نام
        [delete] حذف
       *[other] { $operation }
    } آغاز نشد
    }. کمی بعد دوباره امتحان کنید.
page-write-unsaved = { $scope ->
    [window] پنجره
   *[page] «{ $page }»
    } تغییراتی دارد که Tine نتوانست ذخیره کند{ $mentions ->
    [1] ، و این تغییرات به «{ $from }» اشاره دارند
   *[other] { "" }
    }. آن‌ها را{ $location ->
    [app] { " در برنامه" }
   *[other] { "" }
    } ذخیره یا کنار بگذارید، سپس { $operation ->
    [rename] دوباره برای تغییر نام تلاش کنید
    [delete] دوباره برای حذف تلاش کنید
   *[other] دوباره امتحان کنید
    }.
