/*
 * FPTN Android Client
 * Copyright (C) 2026  Skokov Stanislav, Enin Sergey
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * Website: https://fptn.org
 */

package org.fptn.vpn.views.settings;

import android.annotation.SuppressLint;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.Html;
import android.text.method.LinkMovementMethod;
import android.view.View;
import android.widget.TextView;

import androidx.annotation.Nullable;
import androidx.appcompat.app.AppCompatActivity;
import androidx.appcompat.widget.SwitchCompat;
import androidx.lifecycle.ViewModelProvider;

import com.elvishew.xlog.XLog;
import com.google.android.material.bottomnavigation.BottomNavigationView;

import org.fptn.vpn.R;
import org.fptn.vpn.enums.ConnectionState;
import org.fptn.vpn.services.tile.FptnTileService;
import org.fptn.vpn.services.vpn.FptnService;
import org.fptn.vpn.utils.token.KeySync;
import androidx.appcompat.app.AppCompatDelegate;
import androidx.core.os.LocaleListCompat;
import android.widget.EditText;
import org.fptn.vpn.utils.PermissionsUtils;
import org.fptn.vpn.utils.SharedPrefUtils;
import org.fptn.vpn.views.CustomBottomNavigationListener;
import org.fptn.vpn.views.backup.BackupSettingsActivity;
import org.fptn.vpn.views.experimentalsettings.ExperimentalSettingsActivity;
import org.fptn.vpn.views.log.LogsActivity;
import org.fptn.vpn.views.splash.SplashActivity;
import org.fptn.vpn.views.bypassmethod.BypassMethodsActivity;
import org.fptn.vpn.views.perappvpn.PerAppVpnModeActivity;
import org.fptn.vpn.views.updatetoken.UpdateTokenActivity;

public class SettingsActivity extends org.fptn.vpn.views.PusyaActivity {
    private final String TAG = this.getClass().getSimpleName();

    private SettingsViewModel viewModel;

    private SwitchCompat permissionBatteryOptimizationButton;
    private SwitchCompat permissionBackgroundDataTransferButton;
    private BottomNavigationView bottomNavigationView;

    @Override
    protected void onCreate(@Nullable Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.settings_layout);

        initializeVariable();
        if (savedInstanceState == null) animateTab(findViewById(R.id.scrollView), true);
    }

    @Override
    public void finish() {
        super.finish();
        overridePendingTransition(0, 0);
    }

    @SuppressLint("InlinedApi")
    private void initializeVariable() {
        bottomNavigationView = findViewById(R.id.bottomNavBar);
        bottomNavigationView.setSelectedItemId(R.id.menuSettings);
        bottomNavigationView.setOnItemSelectedListener(new CustomBottomNavigationListener(this, R.id.menuSettings));


        viewModel = new ViewModelProvider(this).get(SettingsViewModel.class);

        try {
            PackageInfo pInfo = this.getPackageManager().getPackageInfo(this.getPackageName(), 0);
            final String version = pInfo.versionName;

            TextView versionTextView = findViewById(R.id.settings_fptn_version);
            versionTextView.setText(version);
        } catch (PackageManager.NameNotFoundException e) {
            XLog.tag(TAG).e("Failed to read app version: %s", e.getMessage());
        }

        // about
        TextView about = findViewById(R.id.settings_about);
        about.setText(Html.fromHtml(getString(R.string.info_message_html), Html.FROM_HTML_MODE_LEGACY));
        about.setMovementMethod(LinkMovementMethod.getInstance());

        setupPreferences();
        setupSync();

        // Permission settings
        permissionBatteryOptimizationButton = findViewById(R.id.permission_battery_optimization_button);
        permissionBatteryOptimizationButton.setOnClickListener(view -> requestBatteryOptimisationPermission());

        permissionBackgroundDataTransferButton = findViewById(R.id.permission_background_data_transfer_button);
        permissionBackgroundDataTransferButton.setOnClickListener(view -> requestBackgroundDataTransferPermission());

        // Set on click listeners
        View updateTokenLayout = findViewById(R.id.update_token_layout);
        updateTokenLayout.setOnClickListener(this::onUpdateToken);

        View experimentalFeaturesLayout = findViewById(R.id.experimental_features_layout);
        experimentalFeaturesLayout.setOnClickListener(this::onExperimentalSettings);

        View logoutLayout = findViewById(R.id.logout_layout);
        logoutLayout.setOnClickListener(this::onLogout);

        // NEW: Bypass methods layout click listener
        View bypassMethodsLayout = findViewById(R.id.bypass_methods_layout);
        bypassMethodsLayout.setOnClickListener(this::onBypassMethods);

        // NEW: Per-app VPN mode layout click listener
        View perAppVPNLayout = findViewById(R.id.per_app_vpn_mode_layout);
        perAppVPNLayout.setOnClickListener(this::perAppVpnMode);

        // Logs viewer
        View logsViewerLayout = findViewById(R.id.logs_viewer_layout);
        if (logsViewerLayout != null) {
            logsViewerLayout.setOnClickListener(v -> {
                Intent intent = new Intent(SettingsActivity.this, LogsActivity.class);
                startActivity(intent);
            });
        }

        // Backups
        View backupSettingsLayout = findViewById(R.id.backup_settings_layout);
        backupSettingsLayout.setOnClickListener(v -> {
            Intent intent = new Intent(SettingsActivity.this, BackupSettingsActivity.class);
            startActivity(intent);
        });
    }

    @Override
    protected void onResume() {
        super.onResume();

        bottomNavigationView.setSelectedItemId(R.id.menuSettings);

        ((SwitchCompat) findViewById(R.id.kill_switch_switch)).setChecked(SharedPrefUtils.getKillSwitchEnabled(this));
        setPermissionButtonState(PermissionsUtils.checkBatteryOptimizations(this), permissionBatteryOptimizationButton);
        setPermissionButtonState(PermissionsUtils.checkBackgroundDataTransferRestrictions(this), permissionBackgroundDataTransferButton);
    }

    private void setupPreferences() {
        TextView theme = findViewById(R.id.theme_value);
        String[] themes = getResources().getStringArray(R.array.theme_names);
        int selected = appearance().getInt("theme", 0);
        theme.setText(themes[selected]);
        ((View) theme.getParent()).setOnClickListener(v -> new AlertDialog.Builder(this)
                .setTitle(R.string.theme_label)
                .setSingleChoiceItems(themes, selected, (dialog, which) -> {
                    dialog.dismiss();
                    appearance().edit().putInt("theme", which).apply();
                    if (which != selected) recreate();
                }).show());

        TextView language = findViewById(R.id.language_value);
        String[] labels = {getString(R.string.device_label), "Русский", "English", "فارسی"};
        String[] tags = {"", "ru-RU", "en", "fa-IR"};
        String locale = AppCompatDelegate.getApplicationLocales().toLanguageTags();
        int choice = Math.max(0, java.util.Arrays.asList(tags).indexOf(locale));
        language.setText(labels[choice]);
        ((View) language.getParent()).setOnClickListener(v -> new AlertDialog.Builder(this)
                .setTitle(R.string.language_label)
                .setSingleChoiceItems(labels, choice, (dialog, which) -> {
                    dialog.dismiss();
                    AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tags[which]));
                }).show());

        SwitchCompat launch = findViewById(R.id.connect_launch);
        launch.setChecked(appearance().getBoolean("launch", false));
        launch.setOnCheckedChangeListener((v, enabled) -> appearance().edit().putBoolean("launch", enabled).apply());
        SwitchCompat kill = findViewById(R.id.kill_switch_switch);
        kill.setChecked(SharedPrefUtils.getKillSwitchEnabled(this));
        kill.setOnCheckedChangeListener((v, enabled) -> {
            SharedPrefUtils.saveKillSwitchEnabled(this, enabled);
            if (!enabled && FptnTileService.getServiceStateMutableLiveData().getValue() == ConnectionState.BLOCKED) {
                FptnService.startToDisconnect(this);
            }
        });
        findViewById(R.id.kill_switch_system_button).setOnClickListener(v ->
                startActivity(new Intent(Settings.ACTION_VPN_SETTINGS)));
        FptnTileService.getServiceStateMutableLiveData().observe(this, state -> {
            boolean active = state != null && state.isActiveState();
            findViewById(R.id.active_hint).setVisibility(active ? View.VISIBLE : View.GONE);
            for (int id : new int[]{R.id.update_token_layout, R.id.logout_layout}) {
                findViewById(id).setAlpha(active ? 0.55f : 1f);
            }
        });
    }

    private boolean accountLocked() {
        ConnectionState state = FptnTileService.getServiceStateMutableLiveData().getValue();
        if (state == null || !state.isActiveState()) return false;
        android.widget.Toast.makeText(this, R.string.wait_off, android.widget.Toast.LENGTH_SHORT).show();
        return true;
    }

    private void setupSync() {
        View panel = findViewById(R.id.sync_panel);
        findViewById(R.id.sync_expand).setOnClickListener(v ->
                panel.setVisibility(panel.getVisibility() == View.VISIBLE ? View.GONE : View.VISIBLE));
        EditText input = findViewById(R.id.sync_input);
        TextView run = findViewById(R.id.sync_run);
        TextView message = findViewById(R.id.sync_status);
        View remove = findViewById(R.id.sync_remove);
        run.setOnClickListener(v -> {
            String link = KeySync.linked(this) ? null : input.getText().toString();
            input.setText("");
            KeySync.check(this, link);
        });
        remove.setOnClickListener(v -> KeySync.unlink(this));
        androidx.lifecycle.Observer<Integer> render = result -> {
            boolean linked = KeySync.linked(this);
            boolean busy = result != null && result == R.string.sync_busy;
            input.setVisibility(linked ? View.GONE : View.VISIBLE);
            run.setText(linked ? R.string.sync_check : R.string.sync_attach);
            remove.setVisibility(linked ? View.VISIBLE : View.GONE);
            run.setEnabled(!busy);
            remove.setEnabled(!busy);
            if (result != null) message.setText(result);
            else if (linked) message.setText(R.string.sync_enabled);
        };
        render.onChanged(KeySync.status.getValue());
        KeySync.status.observe(this, render);
    }

    private void setPermissionButtonState(boolean isGranted, SwitchCompat switchView) {
        switchView.setEnabled(true);
        if (isGranted) {
            switchView.setClickable(false);
            switchView.setChecked(true);
        } else {
            switchView.setClickable(true);
            switchView.setChecked(false);
        }
    }

    private void requestBatteryOptimisationPermission() {
        new AlertDialog.Builder(this)
                .setTitle(getString(R.string.battery_optimization_request_dialog_title))
                .setMessage(getString(R.string.battery_optimization_request_dialog_text))
                .setPositiveButton(getString(R.string.grant), (d, w) -> {
                    @SuppressLint("BatteryLife") Intent intent = new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS);
                    intent.setData(Uri.parse("package:" + getPackageName()));
                    // On MIUI the OS never reports the exemption back — record that we asked so the
                    // toggle can settle to granted instead of always showing off.
                    SharedPrefUtils.saveBatteryOptimizationRequested(this, true);
                    startActivity(intent);
                })
                .setNegativeButton(getString(R.string.deny), (dialog, which) -> {
                    XLog.tag(TAG).w("Battery optimization exemption denied by user");
                    permissionBatteryOptimizationButton.setChecked(false);
                })
                .show();
    }

    private void requestBackgroundDataTransferPermission() {
        /* If somebody worry about low speed in background - disable restriction on network transfer data*/
        new AlertDialog.Builder(this)
                .setTitle(getString(R.string.background_data_request_dialog_title))
                .setMessage(getString(R.string.background_data_request_dialog_text))
                .setPositiveButton(getString(R.string.grant), (d, w) -> {
                    Intent intent = new Intent(Settings.ACTION_IGNORE_BACKGROUND_DATA_RESTRICTIONS_SETTINGS);
                    intent.setData(Uri.parse("package:" + getPackageName()));
                    startActivity(intent);
                })
                .setNegativeButton(getString(R.string.deny), (dialog, which) -> {
                    XLog.tag(TAG).w("Background data transfer permission denied by user");
                    permissionBackgroundDataTransferButton.setChecked(false);
                })
                .show();
    }

    private void onExperimentalSettings(View view) {
        Intent intent = new Intent(SettingsActivity.this, ExperimentalSettingsActivity.class);
        startActivity(intent);
    }

    public void onLogout(View v) {
        if (accountLocked()) return;
        AlertDialog.Builder builder = new AlertDialog.Builder(this)
                .setTitle(R.string.dialog_logout_title)
                .setMessage(R.string.dialog_logout_message)
                .setPositiveButton(R.string.yes, (dialog, which) -> {
                    dialog.dismiss();
                    KeySync.unlink(this);
                    viewModel.deleteAllServers();
                    // goto Login activity
                    Intent intent = new Intent(SettingsActivity.this, SplashActivity.class);
                    startActivity(intent);
                })
                .setNegativeButton(R.string.no, (dialog, which) -> dialog.dismiss());
        builder.show();
    }

    public void onUpdateToken(View v) {
        if (accountLocked()) return;
        Intent intent = new Intent(SettingsActivity.this, UpdateTokenActivity.class);
        startActivity(intent);
    }

    public void onBypassMethods(View v) {
        Intent intent = new Intent(SettingsActivity.this, BypassMethodsActivity.class);
        startActivity(intent);
    }

    private void perAppVpnMode(View view) {
        Intent intent = new Intent(SettingsActivity.this, PerAppVpnModeActivity.class);
        startActivity(intent);
    }

}
