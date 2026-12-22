package org.fptn.vpn.views;

import android.content.SharedPreferences;
import android.os.Bundle;
import android.util.TypedValue;
import androidx.appcompat.app.AppCompatActivity;
import org.fptn.vpn.R;

public abstract class PusyaActivity extends AppCompatActivity {
    private static final int[] THEMES = {R.style.PusyaDark, R.style.PusyaLight,
            R.style.PusyaGradient, R.style.PusyaPink, R.style.PusyaMono};
    private int applied;

    protected SharedPreferences appearance() {
        return getSharedPreferences("appearance", MODE_PRIVATE);
    }

    protected int color(int attr) {
        TypedValue value = new TypedValue();
        getTheme().resolveAttribute(attr, value, true);
        return value.data;
    }

    @Override
    protected void onCreate(Bundle state) {
        applied = appearance().getInt("theme", 0);
        setTheme(THEMES[applied]);
        super.onCreate(state);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (applied != appearance().getInt("theme", 0)) recreate();
    }
}
