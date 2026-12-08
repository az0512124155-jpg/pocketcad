package app.pocketcad.solidcraft;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.WindowInsets;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Toast;

import androidx.webkit.WebViewAssetLoader;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;

/** Hosts the PocketCAD browser build (SolidCraft's web app) bundled in assets/web, offline. */
public final class MainActivity extends Activity {
    // WebViewAssetLoader's reserved https origin: wasm, workers and storage get a secure origin.
    private static final String HOST = "appassets.androidplatform.net";
    private static final String ORIGIN = "https://" + HOST;
    private static final int OPEN_FILE = 1;

    private WebView editor;
    private ValueCallback<Uri[]> fileResult;
    private ModelDownload downloads;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        FrameLayout root = new FrameLayout(this);
        if (Build.VERSION.SDK_INT >= 30) {
            root.setOnApplyWindowInsetsListener((view, insets) -> {
                Insets safe = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
                return insets;
            });
        }
        editor = new WebView(this);
        root.addView(editor, new FrameLayout.LayoutParams(-1, -1));
        setContentView(root);

        WebViewAssetLoader assets = new WebViewAssetLoader.Builder()
            .setDomain(HOST)
            .addPathHandler("/", new WebViewAssetLoader.AssetsPathHandler(this))
            .build();

        WebSettings settings = editor.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG);
        editor.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri url = request.getUrl();
                if (!isAppOrigin(url)) return null;
                // Served from assets/web/; "/" is the app's index.
                String path = url.getPath() == null || url.getPath().equals("/") ? "/index.html" : url.getPath();
                return assets.shouldInterceptRequest(url.buildUpon().path("/web" + path).build());
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri url = request.getUrl();
                if (!request.isForMainFrame() || isAppOrigin(url)) return false;
                if ("https".equals(url.getScheme())) openExternal(url);
                return true;
            }
        });
        editor.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result,
                                             FileChooserParams params) {
                if (!isAppOrigin(Uri.parse(view.getUrl()))) return false;
                if (fileResult != null) fileResult.onReceiveValue(null);
                fileResult = result;
                try {
                    startActivityForResult(params.createIntent(), OPEN_FILE);
                } catch (ActivityNotFoundException e) {
                    fileResult = null;
                    result.onReceiveValue(null);
                }
                return true;
            }
        });

        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            // The emulator's GLES translator can present a black multisampled WebGL canvas.
            if ("ranchu".equals(Build.HARDWARE) || "goldfish".equals(Build.HARDWARE)) {
                WebViewCompat.addDocumentStartJavaScript(editor, readScript("emulator-gl.js"),
                    Collections.singleton(ORIGIN));
            }
            if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
                downloads = new ModelDownload(this, editor, ORIGIN);
                WebViewCompat.addDocumentStartJavaScript(editor, readScript("download.js"),
                    Collections.singleton(ORIGIN));
            }
        } else {
            Toast.makeText(this, "Update Android System WebView to save exported files.",
                Toast.LENGTH_LONG).show();
        }
        if (state == null || editor.restoreState(state) == null) {
            // WebGL2 path: WebGPU is not available in every Android WebView.
            editor.loadUrl(ORIGIN + "/?webgl");
        }
    }

    private static boolean isAppOrigin(Uri url) {
        return url != null && "https".equals(url.getScheme()) && HOST.equals(url.getHost())
            && (url.getPort() == -1 || url.getPort() == 443);
    }

    private void openExternal(Uri url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, url));
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "No browser available.", Toast.LENGTH_SHORT).show();
        }
    }

    private String readScript(String name) {
        try (InputStream stream = getAssets().open(name);
             ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096];
            int count;
            while ((count = stream.read(buffer)) != -1) bytes.write(buffer, 0, count);
            return new String(bytes.toByteArray(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            throw new IllegalStateException("Cannot read " + name, e);
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (downloads != null && request == ModelDownload.CREATE_FILE) {
            downloads.save(result == RESULT_OK && data != null ? data.getData() : null);
            return;
        }
        if (request == OPEN_FILE && fileResult != null) {
            ValueCallback<Uri[]> callback = fileResult;
            fileResult = null;
            callback.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
        }
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        editor.saveState(state);
    }

    @Override
    public void onBackPressed() {
        if (editor.canGoBack()) editor.goBack();
        else super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        if (downloads != null) downloads.discard();
        if (fileResult != null) fileResult.onReceiveValue(null);
        super.onDestroy();
    }
}
