//! 语音识别接口层。
//!
//! 安卓：通过 JNI 调系统 `android.speech.SpeechRecognizer`，并申请
//! `RECORD_AUDIO` 运行时权限（Manifest 权限在 Dioxus.toml 声明）。
//!
//! 已知限制（未真机验证）：`RecognitionListener` 是 Java 接口，纯 Rust/JNI
//! 无法直接实现回调，所以目前能完成「检查可用性 → 申请权限 → 创建识别器 →
//! startListening」，但识别结果回调还需要一个极小的 Java/Kotlin 辅助类
//! （实现 RecognitionListener 再通过 JNI 回调 Rust）才能把文字填回输入框。
//! `on_result` 参数即为预留的结果回调接口，辅助类接上后在此触发。

/// 开始语音识别。识别到文字时调用 `on_result`（安卓辅助类接通后生效）。
pub fn start_recognition<F>(_on_result: F) -> Result<(), String>
where
    F: FnMut(String) + 'static,
{
    #[cfg(target_os = "android")]
    {
        android::start()
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("语音识别仅在安卓真机可用".to_string())
    }
}

/// 停止语音识别（预留接口）。
pub fn stop_recognition() {}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JObject, JValue};
    use jni::sys::jobject;

    pub fn start() -> Result<(), String> {
        let ctx = ndk_context::android_context();
        // SAFETY: vm/context 由 Dioxus mobile（wry/tao）在启动时注入，
        // 生命周期覆盖整个 App。
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }
            .map_err(|e| format!("获取 JavaVM 失败: {e}"))?;
        let mut env = vm
            .attach_current_thread()
            .map_err(|e| format!("attach 线程失败: {e}"))?;
        let activity = unsafe { JObject::from_raw(ctx.context() as jobject) };

        // 1) 系统识别服务是否可用
        let available = env
            .call_static_method(
                "android/speech/SpeechRecognizer",
                "isRecognitionAvailable",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(&activity)],
            )
            .and_then(|v| v.z())
            .map_err(|e| format!("检查语音识别可用性失败: {e}"))?;
        if !available {
            return Err("这台设备没有可用的语音识别服务".to_string());
        }

        // 2) RECORD_AUDIO 运行时权限（未授权先申请，用户授权后再点一次麦克风）
        let perm = env
            .new_string("android.permission.RECORD_AUDIO")
            .map_err(|e| format!("{e}"))?;
        let granted = env
            .call_method(
                &activity,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&perm)],
            )
            .and_then(|v| v.i())
            .map_err(|e| format!("检查录音权限失败: {e}"))?;
        if granted != 0 {
            // PackageManager.PERMISSION_GRANTED == 0
            let perms = env
                .new_object_array(1, "java/lang/String", &perm)
                .map_err(|e| format!("{e}"))?;
            env.call_method(
                &activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&perms), JValue::Int(1001)],
            )
            .map_err(|e| format!("申请录音权限失败: {e}"))?;
            return Err("请先允许录音权限，授权后再点麦克风".to_string());
        }

        // 3) 创建识别器并开始聆听（中文）
        let recognizer = env
            .call_static_method(
                "android/speech/SpeechRecognizer",
                "createSpeechRecognizer",
                "(Landroid/content/Context;)Landroid/speech/SpeechRecognizer;",
                &[JValue::Object(&activity)],
            )
            .and_then(|v| v.l())
            .map_err(|e| format!("创建识别器失败: {e}"))?;

        let action = env
            .new_string("android.speech.action.RECOGNIZE_SPEECH")
            .map_err(|e| format!("{e}"))?;
        let intent = env
            .new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&action)],
            )
            .map_err(|e| format!("创建识别 Intent 失败: {e}"))?;
        for (key, value) in [
            ("android.speech.extra.LANGUAGE_MODEL", "free_form"),
            ("android.speech.extra.LANGUAGE", "zh-CN"),
            ("android.speech.extra.PROMPT", "请说话"),
        ] {
            let k = env.new_string(key).map_err(|e| format!("{e}"))?;
            let v = env.new_string(value).map_err(|e| format!("{e}"))?;
            env.call_method(
                &intent,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&k), JValue::Object(&v)],
            )
            .map_err(|e| format!("设置识别参数失败: {e}"))?;
        }

        env.call_method(
            &recognizer,
            "startListening",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )
        .map_err(|e| format!("启动语音识别失败: {e}"))?;
        Ok(())
    }
}
