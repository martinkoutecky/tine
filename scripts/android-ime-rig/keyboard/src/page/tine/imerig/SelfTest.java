package page.tine.imerig;

import android.app.Activity;
import android.os.Bundle;
import android.webkit.WebView;

/** A page with one textarea and one contenteditable, inspectable over the WebView debugging socket. */
public class SelfTest extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        WebView.setWebContentsDebuggingEnabled(true);
        WebView web = new WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.setFitsSystemWindows(true);
        setContentView(web);
        web.loadDataWithBaseURL("https://imerig.invalid/", "<!doctype html><meta name=viewport content='width=device-width'>"
            + "<body style='font:20px sans-serif;margin:90px 20px'><textarea id=a rows=3 style='width:95%'></textarea>"
            + "<div id=b contenteditable style='border:1px solid;margin-top:30px;min-height:80px'></div>"
            + "<p id=c>outside</p>", "text/html", "utf-8", null);
    }
}
