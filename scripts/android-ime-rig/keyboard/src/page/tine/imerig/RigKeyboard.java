package page.tine.imerig;

import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.inputmethodservice.InputMethodService;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.util.Base64;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import java.nio.charset.StandardCharsets;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Replays a list of InputConnection calls. The driver sends
 *   adb shell am broadcast -a page.tine.imerig.PLAY -p page.tine.imerig --es id ID --es steps BASE64_JSON
 * and waits for the logcat line "RIG done ID". Every call and its result is one "RIG call" line.
 * InputMethodService's own onFinishInput and onFinishInputView call finishComposingText. A keyboard that overrides
 * them without calling super never ends its composition; step {"op":"neverFinish","on":true} selects that,
 * and "on":"hide" skips only the call made when the keyboard hides (as FUTO Voice Input and Sayboard do).
 */
public class RigKeyboard extends InputMethodService {
    static final String TAG = "TineImeRig";
    private final Handler main = new Handler(Looper.getMainLooper());
    private String running;
    private String neverFinish = "false"; // "false", "true" or "hide"

    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            String id = intent.getStringExtra("id");
            try {
                if (intent.getAction().endsWith(".PING")) { life("pong " + id + " bound=" + bound()); return; }
                byte[] json = Base64.decode(intent.getStringExtra("steps"), Base64.DEFAULT);
                JSONArray steps = new JSONArray(new String(json, StandardCharsets.UTF_8));
                if (running != null) { Log.i(TAG, "RIG error " + id + " busy with " + running); return; }
                running = id;
                Log.i(TAG, "RIG start " + id + " steps=" + steps.length() + " bound=" + bound());
                step(id, steps, 0);
            } catch (Exception e) { fail(id, -1, e); }
        }
    };

    private boolean bound() { return getCurrentInputStarted() && getCurrentInputConnection() != null; }
    private void life(String text) { Log.i(TAG, "RIG life " + text); }
    private void fail(String id, int at, Exception e) {
        running = null;
        Log.i(TAG, "RIG error " + id + " step=" + at + " " + e);
    }

    private void step(String id, JSONArray steps, int at) {
        try {
            if (at == steps.length()) { running = null; Log.i(TAG, "RIG done " + id); return; }
            JSONObject s = steps.getJSONObject(at);
            String op = s.getString("op");
            if (op.equals("delay")) {
                main.postDelayed(() -> step(id, steps, at + 1), s.getLong("ms"));
                return;
            }
            if (op.equals("neverFinish")) {
                neverFinish = s.optString("on", "true");
                main.post(() -> step(id, steps, at + 1));
                return;
            }
            // The connection is asked for on every step: a restarted input has a new one.
            InputConnection ic = getCurrentInputConnection();
            if (ic == null) throw new IllegalStateException("no input connection for " + op);
            boolean ok = call(ic, op, s);
            Log.i(TAG, "RIG call " + id + " " + at + " " + op + " -> " + ok);
            main.post(() -> step(id, steps, at + 1));
        } catch (Exception e) { fail(id, at, e); }
    }

    private boolean call(InputConnection ic, String op, JSONObject s) throws Exception {
        switch (op) {
            case "setComposingText": return ic.setComposingText(s.getString("text"), s.optInt("cursor", 1));
            case "commitText": return ic.commitText(s.getString("text"), s.optInt("cursor", 1));
            case "finishComposingText": return ic.finishComposingText();
            case "setComposingRegion": return ic.setComposingRegion(s.getInt("start"), s.getInt("end"));
            case "setSelection": return ic.setSelection(s.getInt("start"), s.getInt("end"));
            case "deleteSurroundingText": return ic.deleteSurroundingText(s.getInt("before"), s.optInt("after", 0));
            case "performEditorAction": return ic.performEditorAction(s.optInt("action", EditorInfo.IME_ACTION_DONE));
            case "sendKeyEvent": {
                int code = KeyEvent.keyCodeFromString(s.getString("key"));
                if (code == KeyEvent.KEYCODE_UNKNOWN) throw new IllegalArgumentException("key " + s.getString("key"));
                return ic.sendKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, code))
                    & ic.sendKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, code));
            }
            case "beginBatchEdit": return ic.beginBatchEdit();
            case "endBatchEdit": return ic.endBatchEdit();
            case "getTextBeforeCursor": { // read, as keyboards do before they correct; logs the length only
                CharSequence text = ic.getTextBeforeCursor(s.optInt("n", 1000), 0);
                Log.i(TAG, "RIG text before cursor: length " + (text == null ? "null" : text.length()));
                return text != null;
            }
            case "paste": // the current keyboard may set the clipboard; dictation tools deliver their text this way
                getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("rig", s.getString("text")));
                if (!s.has("settle")) return ic.performContextMenuAction(android.R.id.paste);
                // An ordinary paste: the text was copied some time before.
                main.postDelayed(() -> Log.i(TAG, "RIG settled paste -> "
                    + getCurrentInputConnection().performContextMenuAction(android.R.id.paste)), s.getLong("settle"));
                return true;
            case "hide": requestHideSelf(0); return true;
            default: throw new IllegalArgumentException("unknown op " + op);
        }
    }

    @Override public void onCreate() {
        super.onCreate();
        IntentFilter filter = new IntentFilter("page.tine.imerig.PLAY");
        filter.addAction("page.tine.imerig.PING");
        // Exported so that `adb shell` can reach it; this keyboard exists only on a test emulator.
        if (android.os.Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED);
        else registerReceiver(receiver, filter);
        life("create");
    }
    @Override public void onDestroy() { unregisterReceiver(receiver); life("destroy"); super.onDestroy(); }

    /** A plain strip, so the page is resized the way a shown keyboard resizes it. */
    @Override public View onCreateInputView() {
        View strip = new View(this) {
            @Override protected void onMeasure(int w, int h) {
                setMeasuredDimension(MeasureSpec.getSize(w), (int) (200 * getResources().getDisplayMetrics().density));
            }
        };
        strip.setBackgroundColor(0xff335577);
        return strip;
    }
    @Override public boolean onEvaluateFullscreenMode() { return false; }
    @Override public void onStartInput(EditorInfo info, boolean restarting) {
        super.onStartInput(info, restarting);
        life("startInput package=" + info.packageName + " restarting=" + restarting + " textField="
            + ((info.inputType & InputType.TYPE_MASK_CLASS) != 0) + " selection=" + info.initialSelStart + "-" + info.initialSelEnd);
    }
    @Override public void onFinishInput() { 
        life("finishInput neverFinish=" + neverFinish);
        if (!neverFinish.equals("true")) super.onFinishInput();
    }
    @Override public void onFinishInputView(boolean finishing) {
        life("finishInputView finishing=" + finishing);
        if (neverFinish.equals("false")) super.onFinishInputView(finishing);
    }
    @Override public void onUpdateSelection(int os, int oe, int ns, int ne, int cs, int ce) {
        super.onUpdateSelection(os, oe, ns, ne, cs, ce);
        life("selection " + ns + "-" + ne + " composing " + cs + "-" + ce);
    }
}
