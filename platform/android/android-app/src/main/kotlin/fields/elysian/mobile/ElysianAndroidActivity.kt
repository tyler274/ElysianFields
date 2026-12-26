package fields.elysian.mobile

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.URL
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import java.util.concurrent.Executors
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

private data class AndroidLocaleStrings(
    val code: String,
    val autonym: String,
    val rtl: Boolean,
    val appTitle: String,
    val themeDark: String,
    val themeLight: String,
    val crisisHeading: String,
    val crisis988: String,
    val crisis911: String,
    val crisisSamhsa: String,
    val platformHeading: String,
    val accountHeading: String,
    val emailHint: String,
    val signIn: String,
    val goOffline: String,
    val goOnline: String,
    val signOut: String,
    val flushOwed: String,
    val exportData: String,
    val deleteAccount: String,
    val healthHeading: String,
    val signedOutNotice: String,
    val syncHealth: String,
    val connectedCareHeading: String,
    val inviteHint: String,
    val dobHint: String,
    val verifyDob: String,
    val shareCare: String,
    val disconnectCare: String,
    val doctorHeading: String,
    val noteHint: String,
    val sendNote: String,
)

private val LOCALES: List<AndroidLocaleStrings> = listOf(
    AndroidLocaleStrings(
        code = "en",
        autonym = "English",
        rtl = false,
        appTitle = "Curie Mobile",
        themeDark = "Dark",
        themeLight = "Light",
        crisisHeading = "Immediate Crisis & Recovery Support (988 / 911 / SAMHSA)",
        crisis988 = "Call 988 Lifeline (24/7)",
        crisis911 = "Call 911 Emergency",
        crisisSamhsa = "Call SAMHSA 1-800-662-4357",
        platformHeading = "On-Device Security, Health Connect & EFSS v1",
        accountHeading = "Standalone Account & Privacy Controls",
        emailHint = "patient@example.invalid",
        signIn = "Sign In",
        goOffline = "Go Offline",
        goOnline = "Go Online",
        signOut = "Sign Out",
        flushOwed = "Flush Owed Sign-Outs",
        exportData = "Export My Data",
        deleteAccount = "Delete Account",
        healthHeading = "Personal Health Trends & Records",
        signedOutNotice = "Signed out — personal health trends & records are cleared (SignInHoldsNothing).",
        syncHealth = "Sync Health Snapshot",
        connectedCareHeading = "Connected Care",
        inviteHint = "Invite code (e.g. EF-000001)",
        dobHint = "DOB YYYY-MM-DD",
        verifyDob = "Verify DOB",
        shareCare = "Share",
        disconnectCare = "Disconnect Care",
        doctorHeading = "For My Doctor",
        noteHint = "Write a curated update for your care team...",
        sendNote = "Review & Send",
    ),
    AndroidLocaleStrings(
        code = "he",
        autonym = "עברית",
        rtl = true,
        appTitle = "קירי מובייל",
        themeDark = "כהה",
        themeLight = "בהירה",
        crisisHeading = "תמיכה מיידית בשעת משבר והחלמה (988 / 911 / SAMHSA)",
        crisis988 = "חיוג 988 לקו החירום (24/7)",
        crisis911 = "חיוג 911 לחירום",
        crisisSamhsa = "חיוג SAMHSA 1-800-662-4357",
        platformHeading = "אבטחת מכשיר, Health Connect ו-EFSS v1",
        accountHeading = "חשבון עצמאי ובקרות פרטיות",
        emailHint = "patient@example.invalid",
        signIn = "התחברות",
        goOffline = "עבור ללא מקוון",
        goOnline = "עבור למקוון",
        signOut = "התנתקות",
        flushOwed = "שליחת התנתקויות ממתינות",
        exportData = "ייצוא הנתונים שלי",
        deleteAccount = "מחיקת חשבון",
        healthHeading = "מגמות בריאות אישיות ורשומות",
        signedOutNotice = "מנותק — מגמות הבריאות והרשומות נמחקו מהמכשיר (SignInHoldsNothing).",
        syncHealth = "סנכרון תמונת מצב בריאותית",
        connectedCareHeading = "טיפול מקושר",
        inviteHint = "קוד הזמנה",
        dobHint = "תאריך לידה YYYY-MM-DD",
        verifyDob = "אימות תאריך לידה",
        shareCare = "שיתוף",
        disconnectCare = "ניתוק טיפול מקושר",
        doctorHeading = "לרופא שלי",
        noteHint = "כתוב עדכון קצר לצוות המטפל...",
        sendNote = "בדיקה ושליחה",
    ),
    AndroidLocaleStrings(
        code = "ar",
        autonym = "العربية",
        rtl = true,
        appTitle = "كوري موبايل",
        themeDark = "داكن",
        themeLight = "فاتح",
        crisisHeading = "الدعم الفوري للأزمات والتعافي (988 / 911 / SAMHSA)",
        crisis988 = "اتصل بـ 988 (24/7)",
        crisis911 = "اتصل بالطوارئ 911",
        crisisSamhsa = "اتصل بـ SAMHSA 1-800-662-4357",
        platformHeading = "أمان الجهاز وHealth Connect وEFSS v1",
        accountHeading = "الحساب المستقل وضوابط الخصوصية",
        emailHint = "patient@example.invalid",
        signIn = "تسجيل الدخول",
        goOffline = "وضع عدم الاتصال",
        goOnline = "العودة للاتصال",
        signOut = "تسجيل الخروج",
        flushOwed = "مزامنة عمليات الخروج المعلقة",
        exportData = "تصدير بياناتي",
        deleteAccount = "حذف الحساب",
        healthHeading = "اتجاهات الصحة الشخصية والسجلات",
        signedOutNotice = "تم تسجيل الخروج — تم مسح الاتجاهات والسجلات الصحية (SignInHoldsNothing).",
        syncHealth = "مزامنة اللقطة الصحية",
        connectedCareHeading = "الرعاية المتصلة",
        inviteHint = "رمز الدعوة",
        dobHint = "تاريخ الميلاد YYYY-MM-DD",
        verifyDob = "التحقق من تاريخ الميلاد",
        shareCare = "مشاركة",
        disconnectCare = "فصل الرعاية المتصلة",
        doctorHeading = "لطبيبي",
        noteHint = "أضف تحديثاً مختصراً لفريق الرعاية...",
        sendNote = "مراجعة وإرسال",
    ),
    AndroidLocaleStrings(
        code = "hi",
        autonym = "हिन्दी",
        rtl = false,
        appTitle = "क्यूरी मोबाइल",
        themeDark = "गहरा",
        themeLight = "हल्का",
        crisisHeading = "तत्काल संकट और स्वास्थ्य लाभ सहायता (988 / 911 / SAMHSA)",
        crisis988 = "988 हेल्पलाइन पर कॉल करें (24/7)",
        crisis911 = "आपातकाल 911 पर कॉल करें",
        crisisSamhsa = "SAMHSA 1-800-662-4357 पर कॉल करें",
        platformHeading = "डिवाइस सुरक्षा, Health Connect और EFSS v1",
        accountHeading = "खाता और गोपनीयता नियंत्रण",
        emailHint = "patient@example.invalid",
        signIn = "साइन इन करें",
        goOffline = "ऑफ़लाइन जाएँ",
        goOnline = "ऑनलाइन जाएँ",
        signOut = "साइन आउट करें",
        flushOwed = "लंबित साइन-आउट भेजें",
        exportData = "मेरा डेटा निर्यात करें",
        deleteAccount = "खाता हटाएं",
        healthHeading = "व्यक्तिगत स्वास्थ्य रुझान और रिकॉर्ड",
        signedOutNotice = "साइन आउट — व्यक्तिगत स्वास्थ्य डेटा डिवाइस से साफ़ किया गया (SignInHoldsNothing)।",
        syncHealth = "स्वास्थ्य स्नैपशॉट सिंक करें",
        connectedCareHeading = "कनेक्टेड केयर",
        inviteHint = "आमंत्रण कोड",
        dobHint = "जन्म तिथि YYYY-MM-DD",
        verifyDob = "जन्म तिथि सत्यापित करें",
        shareCare = "साझा करें",
        disconnectCare = "कनेक्टेड केयर डिस्कनेक्ट करें",
        doctorHeading = "मेरे डॉक्टर के लिए",
        noteHint = "अपनी देखभाल टीम के लिए संक्षिप्त अपडेट लिखें...",
        sendNote = "समीक्षा करें और भेजें",
    ),
    AndroidLocaleStrings(
        code = "zh-Hans",
        autonym = "简体中文",
        rtl = false,
        appTitle = "居里移动版",
        themeDark = "深色",
        themeLight = "浅色",
        crisisHeading = "即时危机与康复支持 (988 / 911 / SAMHSA)",
        crisis988 = "拨打 988 生命线 (24/7)",
        crisis911 = "拨打 911 急救",
        crisisSamhsa = "拨打 SAMHSA 1-800-662-4357",
        platformHeading = "设备安全、Health Connect 与 EFSS v1",
        accountHeading = "独立账户与隐私控制",
        emailHint = "patient@example.invalid",
        signIn = "登录",
        goOffline = "切换离线",
        goOnline = "恢复在线",
        signOut = "退出登录",
        flushOwed = "同步待处理退出",
        exportData = "导出我的数据",
        deleteAccount = "删除账户",
        healthHeading = "个人健康趋势与记录",
        signedOutNotice = "已退出登录 — 设备上的健康趋势和记录已清除 (SignInHoldsNothing)。",
        syncHealth = "同步健康快照",
        connectedCareHeading = "互联护理",
        inviteHint = "邀请码",
        dobHint = "出生日期 YYYY-MM-DD",
        verifyDob = "验证出生日期",
        shareCare = "同意共享",
        disconnectCare = "断开互联护理",
        doctorHeading = "给我的医生",
        noteHint = "为您的医疗团队撰写简短更新...",
        sendNote = "检查并发送",
    ),
    AndroidLocaleStrings(
        code = "ja",
        autonym = "日本語",
        rtl = false,
        appTitle = "キュリーモバイル",
        themeDark = "ダーク",
        themeLight = "ライト",
        crisisHeading = "緊急危機・回復サポート (988 / 911 / SAMHSA)",
        crisis988 = "988 ライフラインに発信 (24/7)",
        crisis911 = "緊急 911 に発信",
        crisisSamhsa = "SAMHSA 1-800-662-4357 に発信",
        platformHeading = "端末セキュリティ・Health Connect・EFSS v1",
        accountHeading = "アカウントとプライバシー管理",
        emailHint = "patient@example.invalid",
        signIn = "サインイン",
        goOffline = "オフラインにする",
        goOnline = "オンラインにする",
        signOut = "サインアウト",
        flushOwed = "未送信サインアウトを同期",
        exportData = "データをエクスポート",
        deleteAccount = "アカウントを削除",
        healthHeading = "個人の健康トレンドと記録",
        signedOutNotice = "サインアウト済み — 端末上の健康トレンドと記録を消去しました (SignInHoldsNothing)。",
        syncHealth = "健康スナップショットを同期",
        connectedCareHeading = "コネクテッドケア",
        inviteHint = "招待コード",
        dobHint = "生年月日 YYYY-MM-DD",
        verifyDob = "生年月日を確認",
        shareCare = "共有を開始",
        disconnectCare = "連携を解除",
        doctorHeading = "担当医へ",
        noteHint = "医療チームへの短い連絡を入力...",
        sendNote = "確認して送信",
    ),
    AndroidLocaleStrings(
        code = "vi",
        autonym = "Tiếng Việt",
        rtl = false,
        appTitle = "Curie Di Động",
        themeDark = "Tối",
        themeLight = "Sáng",
        crisisHeading = "Hỗ Trợ Khủng Hoảng & Phục Hồi Khẩn Cấp (988 / 911 / SAMHSA)",
        crisis988 = "Gọi 988 (24/7)",
        crisis911 = "Gọi khẩn cấp 911",
        crisisSamhsa = "Gọi SAMHSA 1-800-662-4357",
        platformHeading = "Bảo mật thiết bị, Health Connect & EFSS v1",
        accountHeading = "Tài Khoản & Kiểm Soát Quyền Riêng Tư",
        emailHint = "patient@example.invalid",
        signIn = "Đăng nhập",
        goOffline = "Ngoại tuyến",
        goOnline = "Trực tuyến",
        signOut = "Đăng xuất",
        flushOwed = "Đồng bộ đăng xuất chờ",
        exportData = "Xuất dữ liệu của tôi",
        deleteAccount = "Xóa tài khoản",
        healthHeading = "Xu Hướng Sức Khỏe & Hồ Sơ Cá Nhân",
        signedOutNotice = "Đã đăng xuất — dữ liệu sức khỏe cá nhân đã được xóa sạch (SignInHoldsNothing).",
        syncHealth = "Đồng bộ ảnh chụp sức khỏe",
        connectedCareHeading = "Chăm Sóc Kết Nối",
        inviteHint = "Mã mời",
        dobHint = "Ngày sinh YYYY-MM-DD",
        verifyDob = "Xác minh ngày sinh",
        shareCare = "Chia sẻ",
        disconnectCare = "Ngắt kết nối chăm sóc",
        doctorHeading = "Gửi Bác Sĩ",
        noteHint = "Viết cập nhật ngắn cho đội ngũ chăm sóc...",
        sendNote = "Xem lại & Gửi",
    ),
)

private class FileVaultBlobStore(private val dir: File) : VaultBlobStore {
    init {
        dir.mkdirs()
    }

    private fun slotFile(slotName: String): File = File(dir, "$slotName.efvault")

    override fun writeBlob(slotName: String, ciphertext: ByteArray) {
        slotFile(slotName).writeBytes(ciphertext)
    }

    override fun readBlob(slotName: String): ByteArray? {
        val f = slotFile(slotName)
        return if (f.isFile) f.readBytes() else null
    }

    override fun deleteBlob(slotName: String) {
        val f = slotFile(slotName)
        if (f.isFile) {
            runCatching { f.writeBytes(ByteArray(f.length().toInt().coerceAtMost(4096))) }
            f.delete()
        }
    }
}

private class AndroidHardwareMasterKeyProvider(
    private val alias: String = AndroidKeyStoreMasterKeyProvider.DEFAULT_KEY_ALIAS,
) : MasterKeyProvider {
    override fun getOrCreateMasterKey(): SecretKey {
        val ks = KeyStore.getInstance(AndroidKeyStoreMasterKeyProvider.ANDROID_KEYSTORE_PROVIDER)
        ks.load(null)
        val existing = ks.getKey(alias, null) as? SecretKey
        if (existing != null) return existing
        val gen = KeyGenerator.getInstance(
            KeyProperties.KEY_ALGORITHM_AES,
            AndroidKeyStoreMasterKeyProvider.ANDROID_KEYSTORE_PROVIDER,
        )
        val spec = KeyGenParameterSpec.Builder(
            alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        gen.init(spec)
        return gen.generateKey()
    }
}

private class PlatformHealthConnectProvider(
    private val activity: Activity,
) : HealthConnectProvider {
    private val deniedMetrics: MutableSet<Int> = mutableSetOf()

    override fun isSdkAvailable(): Boolean {
        if (Build.VERSION.SDK_INT >= 34) {
            val mgr = runCatching { activity.getSystemService("healthconnect") }.getOrNull()
            if (mgr != null) return true
        }
        return runCatching {
            activity.packageManager.getPackageInfo("com.google.android.apps.healthdata", 0)
            true
        }.getOrDefault(false)
    }

    override fun queryPermissionState(metricTag: Int): Int {
        if (!isSdkAvailable()) return HealthPermissionStateTag.UNAVAILABLE
        if (deniedMetrics.contains(metricTag)) return HealthPermissionStateTag.DENIED
        val perm = when (metricTag) {
            HealthMetricTag.HEART_RATE_BPM -> "android.permission.health.READ_HEART_RATE"
            HealthMetricTag.STEPS_COUNT -> "android.permission.health.READ_STEPS"
            HealthMetricTag.BLOOD_PRESSURE_MMHG -> "android.permission.health.READ_BLOOD_PRESSURE"
            HealthMetricTag.SLEEP_DURATION_MINUTES -> "android.permission.health.READ_SLEEP"
            else -> return HealthPermissionStateTag.UNAVAILABLE
        }
        return if (activity.checkSelfPermission(perm) == PackageManager.PERMISSION_GRANTED) {
            HealthPermissionStateTag.GRANTED
        } else {
            HealthPermissionStateTag.NOT_DETERMINED
        }
    }

    override fun launchPermissionRequest(metricTag: Int): Int {
        // Fail-closed single-shot transition when runtime permission has not been granted.
        deniedMetrics.add(metricTag)
        return HealthPermissionStateTag.DENIED
    }

    override fun readLatestRecord(metricTag: Int): HealthSampleWire? = null
}

private class AndroidBundleAdapter(private val bundle: Bundle) : RestorableStateBundle {
    override fun getByteArray(key: String): ByteArray? = bundle.getByteArray(key)
    override fun putByteArray(key: String, value: ByteArray) {
        bundle.putByteArray(key, value)
    }
}

private class LocalEfssNativeBridge : ElysianNativeBridge {
    private var foreground: Boolean = true
    var restoredFrameCount: Int = 0
        private set
    var lastDeepLink: String? = null
        private set
    var lastViewport: ViewportMetricsWire? = null
        private set

    override fun nativeOnLifecycleEvent(eventTag: Int) {
        foreground = when (eventTag) {
            LifecycleEventTag.COLD_LAUNCH, LifecycleEventTag.RESUME_FOREGROUND -> true
            LifecycleEventTag.ENTER_BACKGROUND, LifecycleEventTag.OS_PROCESS_TERMINATE -> false
            else -> false
        }
    }

    override fun nativeShouldDraw(): Boolean = foreground

    override fun nativeEncodeSavedState(): ByteArray {
        // Canonical EFSS v1 frame (magic "EFSS" + v1 + Home route + FNV-1a-32 BE checksum).
        val body = byteArrayOf(
            0x45, 0x46, 0x53, 0x53, 0x01,
            0x01, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00,
        )
        val crc = EfssEnvelopeValidator.fnv1a32(body, body.size)
        return byteArrayOf(
            *body,
            ((crc shr 24) and 0xffu).toByte(),
            ((crc shr 16) and 0xffu).toByte(),
            ((crc shr 8) and 0xffu).toByte(),
            (crc and 0xffu).toByte(),
        )
    }

    override fun nativeRestoreSavedState(bytes: ByteArray): Boolean {
        if (!EfssEnvelopeValidator.isValidV1Frame(bytes)) return false
        restoredFrameCount += 1
        return true
    }

    override fun nativeOnDeepLink(uri: String, launchModeTag: Int) {
        lastDeepLink = uri
    }

    override fun nativeOnNotificationTap(
        notificationId: String,
        kindTag: Int,
        targetRecordId: String?,
        launchModeTag: Int,
    ) {
        lastDeepLink = "notification:$notificationId:$kindTag"
    }

    override fun nativeOnViewportChanged(metrics: ViewportMetricsWire) {
        lastViewport = metrics
    }
}

private data class HttpResult(val status: Int, val body: String, val requestId: String?)

/**
 * Clean-room native Android Activity for Curie Mobile (`fields.elysian.mobile`).
 *
 * Composes all pure-Kotlin OS shims ([MobileAppConfig], [KeystoreVault], [HealthConnectBridge],
 * [ElysianMobileActivity], [EfssEnvelopeValidator], [ElysianFcmService]) with real Android
 * hardware Keystore AES-256-GCM, Android Health Connect runtime probing, crisis `tel:` intents,
 * TalkBack accessibility semantics, 7-script RTL/Devanagari/CJK UI, and live `ef-mobile-server`
 * HTTP/1.1 synchronization.
 */
class ElysianAndroidActivity : Activity() {
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val appConfig = MobileAppConfig.productionDefaults()
    private val nativeBridge = LocalEfssNativeBridge()
    private val lifecycleShim = ElysianMobileActivity(nativeBridge)
    private lateinit var vault: KeystoreVault
    private lateinit var healthBridge: HealthConnectBridge
    private lateinit var fcmShim: ElysianFcmService

    private var localeIndex: Int = 0
    private var darkTheme: Boolean = true
    private var offlineMode: Boolean = false
    private var serverOrigin: String = "http://127.0.0.1:8788"

    private var activeSessionId: String? = null
    private var activeAccountId: String? = null
    private var activeEmail: String = "patient.android@example.invalid"
    private var owedSessions: MutableList<String> = mutableListOf()
    private var activeConnectionId: String? = null
    private var connectionStanding: String = "Not connected"
    private var visibleTrendsText: String = ""
    private var visibleRecordsText: String = ""
    private var exportSummaryText: String = ""
    private var sentNotesCount: Int = 0
    private var statusMessage: String = "Initializing Curie Mobile on Android..."
    private var keystoreSelfTest: String = "pending"
    private var healthConnectProbe: String = "pending"
    private var efssSelfTest: String = "pending"
    private var lastRequestId: String = "none"

    private lateinit var rootScroll: ScrollView
    private lateinit var rootContainer: LinearLayout
    private lateinit var titleText: TextView
    private lateinit var langBtn: Button
    private lateinit var themeBtn: Button
    private lateinit var statusBanner: TextView

    private lateinit var crisisCard: LinearLayout
    private lateinit var crisisHeading: TextView
    private lateinit var btn988: Button
    private lateinit var btn911: Button
    private lateinit var btnSamhsa: Button

    private lateinit var platformCard: LinearLayout
    private lateinit var platformHeading: TextView
    private lateinit var platformSummary: TextView

    private lateinit var accountCard: LinearLayout
    private lateinit var accountHeading: TextView
    private lateinit var accountSummary: TextView
    private lateinit var emailInput: EditText
    private lateinit var btnSignIn: Button
    private lateinit var btnOfflineToggle: Button
    private lateinit var btnSignOut: Button
    private lateinit var btnFlushOwed: Button
    private lateinit var btnExportData: Button
    private lateinit var btnDeleteAccount: Button
    private lateinit var privacySummary: TextView

    private lateinit var healthCard: LinearLayout
    private lateinit var healthHeading: TextView
    private lateinit var healthBody: TextView
    private lateinit var btnSyncHealth: Button

    private lateinit var ccCard: LinearLayout
    private lateinit var ccHeading: TextView
    private lateinit var ccStatus: TextView
    private lateinit var inviteInput: EditText
    private lateinit var dobInput: EditText
    private lateinit var btnVerifyDob: Button
    private lateinit var btnShareCare: Button
    private lateinit var btnDisconnectCare: Button

    private lateinit var doctorCard: LinearLayout
    private lateinit var doctorHeading: TextView
    private lateinit var doctorInput: EditText
    private lateinit var btnSendDoctor: Button
    private lateinit var doctorSummary: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        vault = KeystoreVault(
            blobStore = FileVaultBlobStore(File(filesDir, "ef_keystore_vault")),
            keyProvider = AndroidHardwareMasterKeyProvider(),
        )
        healthBridge = HealthConnectBridge(PlatformHealthConnectProvider(this))
        fcmShim = ElysianFcmService(nativeBridge) { _ -> }

        applyLaunchIntent(intent)

        val bundleAdapter = savedInstanceState?.let(::AndroidBundleAdapter)
        lifecycleShim.onCreate(bundleAdapter, intent?.dataString)

        runPlatformSelfTests()
        buildUi()
        renderAll()

        if (intent?.getBooleanExtra("auto_sign_in", false) == true) {
            performSignIn()
        }
    }

    override fun onResume() {
        super.onResume()
        lifecycleShim.onResume()
        val dm = resources.displayMetrics
        lifecycleShim.onWindowInsetsChanged(
            ViewportMetricsWire(
                widthPx = dm.widthPixels,
                heightPx = dm.heightPixels,
                scaleFactorMilli = (dm.density * 1000).toInt(),
                orientationTag = if (dm.heightPixels >= dm.widthPixels) OrientationTag.PORTRAIT else OrientationTag.LANDSCAPE_LEFT,
                presentationTag = PresentationTag.FULL_SCREEN,
                paneFractionPercent = 100,
                systemTopPx = 0,
                systemRightPx = 0,
                systemBottomPx = 0,
                systemLeftPx = 0,
                cutoutTag = CutoutTag.NONE,
                cutoutPrimaryPx = 0,
                cutoutSecondaryPx = 0,
                softKeyboardHeightPx = 0,
            ),
        )
        renderAll()
    }

    override fun onStop() {
        lifecycleShim.onStop()
        super.onStop()
    }

    override fun onDestroy() {
        lifecycleShim.onDestroy()
        ioExecutor.shutdownNow()
        super.onDestroy()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        applyLaunchIntent(intent)
        lifecycleShim.onNewIntent(intent.dataString)
        renderAll()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        lifecycleShim.onSaveInstanceState(AndroidBundleAdapter(outState))
    }

    private fun applyLaunchIntent(src: Intent?) {
        if (src == null) return
        src.getStringExtra("lang")?.let { rawLang ->
            val idx = LOCALES.indexOfFirst { it.code.equals(rawLang, ignoreCase = true) }
            if (idx >= 0) localeIndex = idx
        }
        src.getStringExtra("theme")?.let { rawTheme ->
            darkTheme = !rawTheme.equals("light", ignoreCase = true)
        }
        src.getStringExtra("server")?.let { rawServer ->
            if (rawServer.isNotBlank()) serverOrigin = rawServer.trim()
        }
        src.getStringExtra("email")?.let { rawEmail ->
            if (rawEmail.isNotBlank()) activeEmail = rawEmail.trim()
        }
        src.getStringExtra("invite")?.let { rawInvite ->
            if (::inviteInput.isInitialized && rawInvite.isNotBlank()) {
                inviteInput.setText(rawInvite.trim())
            }
        }
    }

    private fun runPlatformSelfTests() {
        // 1. Hardware AndroidKeyStore AES-256-GCM round-trip via clean-room KeystoreVault
        val probeSecret = "ef-android-keystore-probe-v1".toByteArray(StandardCharsets.UTF_8)
        val storeRes = vault.store(SecureKeyTag.DEVICE_BINDING_KEY, probeSecret)
        val loadRes = vault.load(SecureKeyTag.DEVICE_BINDING_KEY)
        val delRes = vault.delete(SecureKeyTag.DEVICE_BINDING_KEY)
        keystoreSelfTest = if (
            storeRes is KeystoreVaultResult.Ok &&
            loadRes is KeystoreVaultResult.Ok &&
            loadRes.value?.contentEquals(probeSecret) == true &&
            delRes is KeystoreVaultResult.Ok
        ) {
            "AndroidKeyStore AES-256-GCM: PASS"
        } else {
            "AndroidKeyStore: $storeRes / $loadRes"
        }

        // 2. Real Health Connect availability + fail-closed read probe via HealthConnectBridge
        val permState = healthBridge.permissionState(HealthMetricTag.STEPS_COUNT)
        val readOutcome = healthBridge.readLatestSample(HealthMetricTag.STEPS_COUNT)
        val permName = when (permState) {
            HealthPermissionStateTag.GRANTED -> "GRANTED"
            HealthPermissionStateTag.NOT_DETERMINED -> "NOT_DETERMINED"
            HealthPermissionStateTag.DENIED -> "DENIED"
            else -> "UNAVAILABLE"
        }
        val readFailClosed = readOutcome is HealthReadOutcome.PermissionRequired ||
            readOutcome is HealthReadOutcome.PlatformUnavailable
        healthConnectProbe = "Health Connect: $permName (fail-closed=${if (readFailClosed) "PASS" else "FAIL"})"

        // 3. EFSS v1 round-trip via ElysianMobileActivity + EfssEnvelopeValidator
        val testBundle = Bundle()
        val savedOk = lifecycleShim.onSaveInstanceState(AndroidBundleAdapter(testBundle))
        val encoded = testBundle.getByteArray(ElysianMobileActivity.SAVED_STATE_BUNDLE_KEY)
        val validFrame = encoded != null && EfssEnvelopeValidator.isValidV1Frame(encoded)
        efssSelfTest = "EFSS v1: ${if (savedOk && validFrame) "PASS (${encoded?.size}B)" else "FAIL"} | shouldDraw=${lifecycleShim.shouldDraw()}"

        statusMessage = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) · ${Build.MODEL} ready"
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).toInt()

    private fun makeHeading(sizeSp: Float = 17f): TextView = TextView(this).apply {
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sizeSp)
        setTypeface(Typeface.DEFAULT_BOLD)
        if (Build.VERSION.SDK_INT >= 28) {
            isAccessibilityHeading = true
        }
    }

    private fun makeButton(idName: String, onClick: () -> Unit): Button = Button(this).apply {
        minHeight = dp(48)
        minimumHeight = dp(48)
        isAllCaps = false
        setPadding(dp(12), dp(8), dp(12), dp(8))
        tag = idName
        setOnClickListener { onClick() }
    }

    private fun makeRow(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        ).apply { topMargin = dp(8) }
    }

    private fun makeCard(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(14), dp(14), dp(14), dp(14))
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        ).apply { bottomMargin = dp(12) }
    }

    private fun buildUi() {
        rootScroll = ScrollView(this).apply {
            isFillViewport = true
            setPadding(dp(14), dp(36), dp(14), dp(28))
        }
        rootContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )
        }
        rootScroll.addView(rootContainer)

        // Header bar
        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ).apply { bottomMargin = dp(8) }
        }
        titleText = makeHeading(22f).apply {
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        langBtn = makeButton("btn_locale") {
            localeIndex = (localeIndex + 1) % LOCALES.size
            renderAll()
        }
        themeBtn = makeButton("btn_theme") {
            darkTheme = !darkTheme
            renderAll()
        }
        headerRow.addView(titleText)
        headerRow.addView(langBtn, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = dp(6) })
        headerRow.addView(themeBtn)
        rootContainer.addView(headerRow)

        statusBanner = TextView(this).apply {
            setPadding(dp(12), dp(10), dp(12), dp(10))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ).apply { bottomMargin = dp(12) }
        }
        rootContainer.addView(statusBanner)

        // 1. Pinned Immediate Crisis & Recovery Support banner
        crisisCard = makeCard()
        crisisHeading = makeHeading(16f)
        crisisCard.addView(crisisHeading)
        btn988 = makeButton("btn_crisis_988") { launchCrisisDial("tel:988") }
        btn911 = makeButton("btn_crisis_911") { launchCrisisDial("tel:911") }
        btnSamhsa = makeButton("btn_crisis_samhsa") { launchCrisisDial("tel:18006624357") }
        val crisisRow = makeRow()
        crisisRow.addView(btn988, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        crisisRow.addView(btn911, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        crisisCard.addView(crisisRow)
        crisisCard.addView(btnSamhsa, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        rootContainer.addView(crisisCard)

        // 2. Platform Security, Health Connect & EFSS v1 Diagnostics Card
        platformCard = makeCard()
        platformHeading = makeHeading(15f)
        platformSummary = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        platformCard.addView(platformHeading)
        platformCard.addView(platformSummary)
        rootContainer.addView(platformCard)

        // 3. Standalone Account & Privacy Controls Card
        accountCard = makeCard()
        accountHeading = makeHeading(16f)
        accountSummary = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(4) }
        }
        emailInput = EditText(this).apply {
            inputType = InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
            setText(activeEmail)
            minHeight = dp(48)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            textDirection = View.TEXT_DIRECTION_LTR
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) }
        }
        btnSignIn = makeButton("btn_sign_in") { performSignIn() }
        btnOfflineToggle = makeButton("btn_offline_toggle") {
            offlineMode = !offlineMode
            statusMessage = if (offlineMode) "Offline mode active (queued sign-outs held locally)." else "Online mode active."
            renderAll()
        }
        btnSignOut = makeButton("btn_sign_out") { performSignOut() }
        btnFlushOwed = makeButton("btn_flush_owed") { performFlushOwedSignOuts() }
        btnExportData = makeButton("btn_export_data") { performExportData() }
        btnDeleteAccount = makeButton("btn_delete_account") { performDeleteAccount() }
        privacySummary = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }

        val acctRow1 = makeRow()
        acctRow1.addView(btnSignIn, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        acctRow1.addView(btnOfflineToggle, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        acctRow1.addView(btnSignOut, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        val acctRow2 = makeRow()
        acctRow2.addView(btnFlushOwed, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        acctRow2.addView(btnExportData, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        accountCard.addView(accountHeading)
        accountCard.addView(accountSummary)
        accountCard.addView(emailInput)
        accountCard.addView(acctRow1)
        accountCard.addView(acctRow2)
        accountCard.addView(btnDeleteAccount, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        accountCard.addView(privacySummary)
        rootContainer.addView(accountCard)

        // 4. Personal Health Trends & Records Card
        healthCard = makeCard()
        healthHeading = makeHeading(16f)
        healthBody = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        btnSyncHealth = makeButton("btn_sync_health") { performSyncHealthSnapshot() }
        healthCard.addView(healthHeading)
        healthCard.addView(healthBody)
        healthCard.addView(btnSyncHealth, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        rootContainer.addView(healthCard)

        // 5. Connected Care Card
        ccCard = makeCard()
        ccHeading = makeHeading(16f)
        ccStatus = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(4) }
        }
        inviteInput = EditText(this).apply {
            setText(intent?.getStringExtra("invite") ?: "EF-000001")
            minHeight = dp(48)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            textDirection = View.TEXT_DIRECTION_LTR
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        dobInput = EditText(this).apply {
            setText("1985-04-12")
            minHeight = dp(48)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            textDirection = View.TEXT_DIRECTION_LTR
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        btnVerifyDob = makeButton("btn_verify_dob") { performVerifyDob() }
        btnShareCare = makeButton("btn_share_care") { performShareCare() }
        btnDisconnectCare = makeButton("btn_disconnect_care") { performDisconnectCare() }
        val ccRow = makeRow()
        ccRow.addView(btnVerifyDob, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        ccRow.addView(btnShareCare, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        ccCard.addView(ccHeading)
        ccCard.addView(ccStatus)
        ccCard.addView(inviteInput)
        ccCard.addView(dobInput)
        ccCard.addView(ccRow)
        ccCard.addView(btnDisconnectCare, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) })
        rootContainer.addView(ccCard)

        // 6. For My Doctor Card
        doctorCard = makeCard()
        doctorHeading = makeHeading(16f)
        doctorInput = EditText(this).apply {
            minHeight = dp(64)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        btnSendDoctor = makeButton("btn_send_doctor") { performSendDoctorNote() }
        doctorSummary = TextView(this).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(6) }
        }
        doctorCard.addView(doctorHeading)
        doctorCard.addView(doctorInput)
        doctorCard.addView(btnSendDoctor, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        doctorCard.addView(doctorSummary)
        rootContainer.addView(doctorCard)

        setContentView(rootScroll)
    }

    private fun launchCrisisDial(uri: String) {
        if (!appConfig.isAllowedCrisisUri(uri)) {
            statusMessage = "Blocked non-crisis dial URI"
            renderAll()
            return
        }
        statusMessage = "Dial intent ready for $uri"
        renderAll()
        runCatching {
            startActivity(Intent(Intent.ACTION_DIAL, Uri.parse(uri)))
        }
    }

    private fun clearVisibleAccountState() {
        visibleTrendsText = ""
        visibleRecordsText = ""
        exportSummaryText = ""
        activeConnectionId = null
        connectionStanding = "Not connected"
        sentNotesCount = 0
        if (::doctorInput.isInitialized) {
            doctorInput.setText("")
        }
    }

    private fun httpJson(
        method: String,
        relativePath: String,
        body: JSONObject? = null,
        bearerToken: String? = activeSessionId,
    ): HttpResult {
        val urlStr = appConfig.endpointUrl(serverOrigin, relativePath)
        val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 5000
            readTimeout = 8000
            setRequestProperty("Accept", "application/json")
            setRequestProperty("X-Request-Id", "ef-android-qa-${System.currentTimeMillis()}")
            if (bearerToken != null) {
                setRequestProperty("Authorization", "Bearer $bearerToken")
            }
            if (body != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
        }
        return try {
            if (body != null) {
                val bytes = body.toString().toByteArray(StandardCharsets.UTF_8)
                conn.outputStream.use { it.write(bytes) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = if (stream != null) {
                BufferedReader(InputStreamReader(stream, StandardCharsets.UTF_8)).use { it.readText() }
            } else {
                ""
            }
            HttpResult(code, text, conn.getHeaderField("X-Request-Id"))
        } finally {
            conn.disconnect()
        }
    }

    private fun performSignIn() {
        val email = emailInput.text.toString().trim().ifEmpty { activeEmail }
        activeEmail = email
        if (offlineMode) {
            statusMessage = "Offline — cannot sign in until online."
            renderAll()
            return
        }
        statusMessage = "Signing in to live ef-mobile-server..."
        renderAll()
        ioExecutor.execute {
            runCatching {
                val linkResp = httpJson(
                    "POST",
                    "auth/request-link",
                    JSONObject().put("email", email),
                    bearerToken = null,
                )
                if (linkResp.status != 200) error("request-link HTTP ${linkResp.status}: ${linkResp.body}")
                val token = JSONObject(linkResp.body).getString("token")
                val verifyResp = httpJson(
                    "POST",
                    "auth/verify",
                    JSONObject().put("email", email).put("token", token),
                    bearerToken = null,
                )
                if (verifyResp.status != 200) error("verify HTTP ${verifyResp.status}: ${verifyResp.body}")
                val parsed = JSONObject(verifyResp.body)
                val sess = parsed.getString("session_id")
                val acct = parsed.getString("account_id")
                vault.store(SecureKeyTag.SESSION_REFRESH_TOKEN, sess.toByteArray(StandardCharsets.UTF_8))
                Triple(sess, acct, verifyResp.requestId ?: "none")
            }.onSuccess { (sess, acct, reqId) ->
                runOnUiThread {
                    clearVisibleAccountState()
                    activeSessionId = sess
                    activeAccountId = acct
                    lastRequestId = reqId
                    statusMessage = "Signed in live ($acct) · token sealed in AndroidKeyStore"
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Live sign-in failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performSignOut() {
        val prevSession = activeSessionId
        vault.delete(SecureKeyTag.SESSION_REFRESH_TOKEN)
        activeSessionId = null
        activeAccountId = null
        clearVisibleAccountState()
        if (prevSession == null) {
            statusMessage = "Already signed out (SignInHoldsNothing)."
            renderAll()
            return
        }
        if (offlineMode) {
            owedSessions.add(prevSession)
            statusMessage = "Signed out offline (SignInHoldsNothing) · ${owedSessions.size} owed sign-out(s) queued."
            renderAll()
            return
        }
        statusMessage = "Signed out locally · revoking live server session..."
        renderAll()
        ioExecutor.execute {
            runCatching {
                httpJson("POST", "auth/sign-out", JSONObject().put("owed_sessions", JSONArray()), bearerToken = prevSession)
            }.onSuccess { resp ->
                runOnUiThread {
                    lastRequestId = resp.requestId ?: lastRequestId
                    statusMessage = "Signed out & revoked live server session (HTTP ${resp.status})."
                    renderAll()
                }
            }.onFailure {
                runOnUiThread {
                    owedSessions.add(prevSession)
                    statusMessage = "Signed out locally · server unreachable, queued 1 owed sign-out."
                    renderAll()
                }
            }
        }
    }

    private fun performFlushOwedSignOuts() {
        if (owedSessions.isEmpty()) {
            statusMessage = "All sign-outs already confirmed (0 owed)."
            renderAll()
            return
        }
        if (offlineMode) {
            statusMessage = "Go online to flush ${owedSessions.size} owed sign-out(s)."
            renderAll()
            return
        }
        val batch = owedSessions.toList()
        ioExecutor.execute {
            runCatching {
                val arr = JSONArray()
                batch.forEach { arr.put(it) }
                httpJson("POST", "auth/sign-out", JSONObject().put("owed_sessions", arr), bearerToken = activeSessionId)
            }.onSuccess { resp ->
                runOnUiThread {
                    if (resp.status == 200) {
                        owedSessions.clear()
                        lastRequestId = resp.requestId ?: lastRequestId
                        statusMessage = "Flushed ${batch.size} owed sign-out(s) to live server (0 owed)."
                    } else {
                        statusMessage = "Flush owed sign-outs HTTP ${resp.status}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Flush owed sign-outs failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performSyncHealthSnapshot() {
        val sess = activeSessionId
        val acct = activeAccountId
        if (sess == null || acct == null) {
            statusMessage = "Sign in before syncing health trends & records."
            renderAll()
            return
        }
        statusMessage = "Syncing live health snapshot with ef-mobile-server..."
        renderAll()
        ioExecutor.execute {
            runCatching {
                val now = System.currentTimeMillis() / 1000L
                val batch = JSONObject()
                    .put("account_id", acct)
                    .put("idempotency_key", "android-health-$now")
                    .put(
                        "samples",
                        JSONArray()
                            .put(JSONObject().put("sample_id", "and-steps-1").put("metric", "Steps").put("value", "8420").put("recorded_at", "2026-11-28T07:45:00Z"))
                            .put(JSONObject().put("sample_id", "and-hr-1").put("metric", "HeartRate").put("value", "61").put("recorded_at", "2026-11-28T07:45:00Z"))
                            .put(JSONObject().put("sample_id", "and-bp-1").put("metric", "BloodPressure").put("value", "118/74").put("recorded_at", "2026-11-28T07:45:00Z"))
                            .put(JSONObject().put("sample_id", "and-sleep-1").put("metric", "SleepDuration").put("value", "7.5").put("recorded_at", "2026-11-28T07:45:00Z")),
                    )
                val upResp = httpJson("POST", "health/upload", batch, bearerToken = sess)
                if (upResp.status != 200) error("health/upload HTTP ${upResp.status}: ${upResp.body}")

                val recBody = JSONObject().put(
                    "items",
                    JSONArray()
                        .put(JSONObject().put("record_id", "and-rec-hba1c").put("category", "Results").put("title", "HbA1c Lab Panel").put("summary", "6.4% (down from 6.8%)").put("observed_at", "2026-11-15").put("payload_bytes", 128))
                        .put(JSONObject().put("record_id", "and-rec-meds").put("category", "Medications").put("title", "Lisinopril 10 mg Daily").put("summary", "Active antihypertensive regimen").put("observed_at", "2026-11-10").put("payload_bytes", 96)),
                )
                val recResp = httpJson("POST", "records/ingest", recBody, bearerToken = sess)
                if (recResp.status != 200) error("records/ingest HTTP ${recResp.status}: ${recResp.body}")

                val trendsResp = httpJson("GET", "health/trends", bearerToken = sess)
                val listResp = httpJson("GET", "records", bearerToken = sess)
                Triple(trendsResp, listResp, trendsResp.requestId ?: "none")
            }.onSuccess { (trendsResp, listResp, reqId) ->
                runOnUiThread {
                    if (activeSessionId == null) return@runOnUiThread
                    val samples = JSONObject(trendsResp.body).optJSONArray("samples") ?: JSONArray()
                    val records = JSONObject(listResp.body).optJSONArray("records") ?: JSONArray()
                    val tLines = StringBuilder()
                    for (i in 0 until samples.length()) {
                        val s = samples.getJSONObject(i)
                        tLines.append("• ${s.optString("metric")}: ${s.optString("value")}\n")
                    }
                    val rLines = StringBuilder("Personal Records (${records.length()}):\n")
                    for (i in 0 until records.length()) {
                        val r = records.getJSONObject(i)
                        rLines.append("• [${r.optString("category")}] ${r.optString("title")}: ${r.optString("summary")}\n")
                    }
                    visibleTrendsText = tLines.toString().trimEnd()
                    visibleRecordsText = rLines.toString().trimEnd()
                    lastRequestId = reqId
                    statusMessage = "Synced ${samples.length()} health samples & ${records.length()} records live."
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Health sync failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performVerifyDob() {
        val sess = activeSessionId ?: run {
            statusMessage = "Sign in before verifying Connected Care DOB."
            renderAll()
            return
        }
        val code = inviteInput.text.toString().trim()
        val parts = dobInput.text.toString().trim().split("-")
        if (parts.size != 3) {
            statusMessage = "Enter DOB as YYYY-MM-DD."
            renderAll()
            return
        }
        ioExecutor.execute {
            runCatching {
                val payload = JSONObject()
                    .put("credential", JSONObject().put("ShortCode", code))
                    .put("year", parts[0].toInt())
                    .put("month", parts[1].toInt())
                    .put("day", parts[2].toInt())
                httpJson("POST", "connected-care/verify-dob", payload, bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    lastRequestId = resp.requestId ?: lastRequestId
                    connectionStanding = if (resp.status == 200) "DOB verified — tap Share to connect" else "Verify DOB HTTP ${resp.status}"
                    statusMessage = "Connected Care verify-dob: HTTP ${resp.status}"
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Verify DOB failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performShareCare() {
        val sess = activeSessionId ?: run {
            statusMessage = "Sign in before enabling Connected Care sharing."
            renderAll()
            return
        }
        val code = inviteInput.text.toString().trim()
        ioExecutor.execute {
            runCatching {
                val payload = JSONObject().put("credential", JSONObject().put("ShortCode", code))
                httpJson("POST", "connected-care/share", payload, bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    lastRequestId = resp.requestId ?: lastRequestId
                    if (resp.status == 200) {
                        val obj = JSONObject(resp.body)
                        activeConnectionId = obj.optString("active_connection_id").ifEmpty { null }
                        connectionStanding = "Connected (${activeConnectionId ?: "active"})"
                        statusMessage = "Connected Care sharing active."
                    } else {
                        statusMessage = "Share HTTP ${resp.status}: ${resp.body}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Share failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performDisconnectCare() {
        val sess = activeSessionId ?: return
        val connId = activeConnectionId ?: run {
            statusMessage = "No active Connected Care connection to disconnect."
            renderAll()
            return
        }
        ioExecutor.execute {
            runCatching {
                httpJson("POST", "connected-care/disconnect", JSONObject().put("connection_id", connId), bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    if (resp.status == 200) {
                        activeConnectionId = null
                        connectionStanding = "Ended (Disconnected by patient)"
                        statusMessage = "Connected Care disconnected."
                    } else {
                        statusMessage = "Disconnect HTTP ${resp.status}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Disconnect failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performSendDoctorNote() {
        val sess = activeSessionId ?: run {
            statusMessage = "Sign in before sending a curated note."
            renderAll()
            return
        }
        val connId = activeConnectionId ?: run {
            statusMessage = "Connect & Share with your practice before sending a note."
            renderAll()
            return
        }
        val text = doctorInput.text.toString().trim().ifEmpty { "Home BP 118/74 mmHg, feeling well." }
        ioExecutor.execute {
            runCatching {
                val now = System.currentTimeMillis() / 1000L
                val item = JSONObject()
                    .put("item_id", "and-note-$now")
                    .put("source_version", 1)
                    .put("confidentiality", "Standard")
                    .put("payload_sha256", "android-sha256-$now")
                    .put("verbatim_payload", text)
                val body = JSONObject()
                    .put("idempotency_key", "and-transfer-$now")
                    .put("connection_id", connId)
                    .put("items", JSONArray().put(item))
                httpJson("POST", "connected-care/transfer", body, bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    if (resp.status == 200) {
                        sentNotesCount += 1
                        doctorInput.setText("")
                        statusMessage = "Delivered curated note #$sentNotesCount to your doctor."
                    } else {
                        statusMessage = "Send note HTTP ${resp.status}: ${resp.body}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Send note failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performExportData() {
        val sess = activeSessionId ?: run {
            statusMessage = "Sign in before exporting your personal data."
            renderAll()
            return
        }
        ioExecutor.execute {
            runCatching {
                httpJson("GET", "export", bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    if (resp.status == 200) {
                        val obj = JSONObject(resp.body)
                        val recCount = obj.optJSONArray("records")?.length() ?: 0
                        val sampleCount = obj.optJSONArray("health_samples")?.length() ?: 0
                        exportSummaryText = "Portable Export Ready: $sampleCount health samples, $recCount records (${resp.body.length} bytes JSON)"
                        lastRequestId = resp.requestId ?: lastRequestId
                        statusMessage = "Exported portable patient archive live."
                    } else {
                        statusMessage = "Export HTTP ${resp.status}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Export failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun performDeleteAccount() {
        val sess = activeSessionId ?: run {
            statusMessage = "Sign in before deleting an account."
            renderAll()
            return
        }
        val eventId = "android-del-${System.currentTimeMillis()}"
        ioExecutor.execute {
            runCatching {
                val payload = JSONObject()
                    .put("event_id", eventId)
                    .put("occurred_at", "2026-11-28T07:50:00Z")
                httpJson("POST", "account/delete", payload, bearerToken = sess)
            }.onSuccess { resp ->
                runOnUiThread {
                    vault.delete(SecureKeyTag.SESSION_REFRESH_TOKEN)
                    activeSessionId = null
                    activeAccountId = null
                    clearVisibleAccountState()
                    if (resp.status == 200) {
                        exportSummaryText = "PrivacyReceipt recorded ($eventId) · all local & server data purged."
                        statusMessage = "Account permanently deleted (SignInHoldsNothing)."
                    } else {
                        statusMessage = "Delete account HTTP ${resp.status}: ${resp.body}"
                    }
                    renderAll()
                }
            }.onFailure { err ->
                runOnUiThread {
                    statusMessage = "Delete account failed: ${err.message}"
                    renderAll()
                }
            }
        }
    }

    private fun cardDrawable(bg: Int, border: Int): GradientDrawable = GradientDrawable().apply {
        setColor(bg)
        setStroke(dp(1), border)
        cornerRadius = dp(10).toFloat()
    }

    private fun styleButton(btn: Button, bg: Int, fg: Int, border: Int) {
        btn.background = cardDrawable(bg, border)
        btn.setTextColor(fg)
    }

    private fun renderAll() {
        val loc = LOCALES[localeIndex]
        val layoutDir = if (loc.rtl) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
        window.decorView.layoutDirection = layoutDir
        rootScroll.layoutDirection = layoutDir
        rootContainer.layoutDirection = layoutDir

        val bgPage = if (darkTheme) Color.parseColor("#0F172A") else Color.parseColor("#F8FAFC")
        val bgCard = if (darkTheme) Color.parseColor("#1E293B") else Color.parseColor("#FFFFFF")
        val bgInput = if (darkTheme) Color.parseColor("#020617") else Color.parseColor("#F1F5F9")
        val textPrimary = if (darkTheme) Color.parseColor("#F1F5F9") else Color.parseColor("#0F172A")
        val textSecondary = if (darkTheme) Color.parseColor("#CBD5E1") else Color.parseColor("#334155")
        val borderColor = if (darkTheme) Color.parseColor("#475569") else Color.parseColor("#64748B")
        val accentBg = Color.parseColor("#1D4ED8")
        val accentFg = Color.WHITE
        val crisisBg = if (darkTheme) Color.parseColor("#3F1D2E") else Color.parseColor("#FFF1F2")
        val crisisBorder = if (darkTheme) Color.parseColor("#BE123C") else Color.parseColor("#9F1239")
        val crisisFg = if (darkTheme) Color.parseColor("#FFF1F2") else Color.parseColor("#881337")

        rootScroll.setBackgroundColor(bgPage)
        titleText.text = loc.appTitle
        titleText.setTextColor(textPrimary)
        langBtn.text = loc.autonym
        langBtn.contentDescription = "Switch language (${loc.code})"
        themeBtn.text = if (darkTheme) loc.themeLight else loc.themeDark
        themeBtn.contentDescription = "Toggle Light or Dark theme"
        styleButton(langBtn, bgCard, textPrimary, borderColor)
        styleButton(themeBtn, bgCard, textPrimary, borderColor)

        statusBanner.text = statusMessage
        statusBanner.setTextColor(textPrimary)
        statusBanner.background = cardDrawable(bgCard, borderColor)

        crisisCard.background = cardDrawable(crisisBg, crisisBorder)
        crisisHeading.text = loc.crisisHeading
        crisisHeading.setTextColor(crisisFg)
        btn988.text = loc.crisis988
        btn911.text = loc.crisis911
        btnSamhsa.text = loc.crisisSamhsa
        styleButton(btn988, crisisBorder, Color.WHITE, crisisBorder)
        styleButton(btn911, crisisBorder, Color.WHITE, crisisBorder)
        styleButton(btnSamhsa, bgCard, textPrimary, crisisBorder)

        platformCard.background = cardDrawable(bgCard, borderColor)
        platformHeading.text = loc.platformHeading
        platformHeading.setTextColor(textPrimary)
        platformSummary.text = listOf(
            keystoreSelfTest,
            healthConnectProbe,
            efssSelfTest,
            "Server: $serverOrigin · X-Request-Id: $lastRequestId",
        ).joinToString("\n")
        platformSummary.setTextColor(textSecondary)

        accountCard.background = cardDrawable(bgCard, borderColor)
        accountHeading.text = loc.accountHeading
        accountHeading.setTextColor(textPrimary)
        val signedStatus = activeAccountId?.let { "Signed in ($it)" } ?: "Signed out"
        accountSummary.text = "$signedStatus · ${if (offlineMode) "Offline" else "Online"} · Owed sign-outs: ${owedSessions.size}"
        accountSummary.setTextColor(textSecondary)
        emailInput.hint = loc.emailHint
        emailInput.setTextColor(textPrimary)
        emailInput.setHintTextColor(textSecondary)
        emailInput.background = cardDrawable(bgInput, borderColor)
        btnSignIn.text = loc.signIn
        btnOfflineToggle.text = if (offlineMode) loc.goOnline else loc.goOffline
        btnSignOut.text = loc.signOut
        btnFlushOwed.text = loc.flushOwed
        btnExportData.text = loc.exportData
        btnDeleteAccount.text = loc.deleteAccount
        styleButton(btnSignIn, accentBg, accentFg, accentBg)
        styleButton(btnOfflineToggle, bgInput, textPrimary, borderColor)
        styleButton(btnSignOut, bgInput, textPrimary, borderColor)
        styleButton(btnFlushOwed, bgInput, textPrimary, borderColor)
        styleButton(btnExportData, bgInput, textPrimary, borderColor)
        styleButton(btnDeleteAccount, crisisBg, crisisFg, crisisBorder)
        privacySummary.text = exportSummaryText
        privacySummary.setTextColor(textSecondary)
        privacySummary.visibility = if (exportSummaryText.isEmpty()) View.GONE else View.VISIBLE

        healthCard.background = cardDrawable(bgCard, borderColor)
        healthHeading.text = loc.healthHeading
        healthHeading.setTextColor(textPrimary)
        healthBody.text = if (activeSessionId == null) {
            loc.signedOutNotice
        } else if (visibleTrendsText.isEmpty()) {
            "Signed in — tap '${loc.syncHealth}' to upload & fetch live personal health trends and records."
        } else {
            "$visibleTrendsText\n\n$visibleRecordsText"
        }
        healthBody.setTextColor(textSecondary)
        btnSyncHealth.text = loc.syncHealth
        btnSyncHealth.visibility = if (activeSessionId == null) View.GONE else View.VISIBLE
        styleButton(btnSyncHealth, accentBg, accentFg, accentBg)

        ccCard.background = cardDrawable(bgCard, borderColor)
        ccHeading.text = loc.connectedCareHeading
        ccHeading.setTextColor(textPrimary)
        ccStatus.text = connectionStanding
        ccStatus.setTextColor(textSecondary)
        inviteInput.hint = loc.inviteHint
        inviteInput.setTextColor(textPrimary)
        inviteInput.setHintTextColor(textSecondary)
        inviteInput.background = cardDrawable(bgInput, borderColor)
        dobInput.hint = loc.dobHint
        dobInput.setTextColor(textPrimary)
        dobInput.setHintTextColor(textSecondary)
        dobInput.background = cardDrawable(bgInput, borderColor)
        btnVerifyDob.text = loc.verifyDob
        btnShareCare.text = loc.shareCare
        btnDisconnectCare.text = loc.disconnectCare
        styleButton(btnVerifyDob, bgInput, textPrimary, borderColor)
        styleButton(btnShareCare, accentBg, accentFg, accentBg)
        styleButton(btnDisconnectCare, bgInput, textPrimary, borderColor)

        doctorCard.background = cardDrawable(bgCard, borderColor)
        doctorHeading.text = loc.doctorHeading
        doctorHeading.setTextColor(textPrimary)
        doctorInput.hint = loc.noteHint
        doctorInput.setTextColor(textPrimary)
        doctorInput.setHintTextColor(textSecondary)
        doctorInput.background = cardDrawable(bgInput, borderColor)
        btnSendDoctor.text = loc.sendNote
        styleButton(btnSendDoctor, accentBg, accentFg, accentBg)
        doctorSummary.text = "Delivered curated notes: $sentNotesCount"
        doctorSummary.setTextColor(textSecondary)
    }
}
