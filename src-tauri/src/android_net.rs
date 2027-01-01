//! Android 专属：为茶水间局域网发现申请 Wi-Fi 组播锁（`WifiManager.MulticastLock`）。
//!
//! 背景：Android 的 Wi-Fi 芯片在默认状态下会过滤组播/广播帧；`gws-net` 的发现引擎同时用
//! 子网广播与组播（239.x）公告自己并监听同事，不持锁时常常「发得出去、收不到别人」。
//! 这里在应用启动时通过 JNI 向系统申请一把不计数（non-reference-counted）的组播锁并全程持有，
//! 权限 `CHANGE_WIFI_MULTICAST_STATE` 已写在 `AndroidManifest.xml`。
//!
//! 失败不阻塞启动：没有锁时仍可用茶水间的「手动探测」按对方 IP 直连。

#[cfg(target_os = "android")]
pub fn acquire_multicast_lock() {
    use jni::objects::{GlobalRef, JObject, JValue};
    use std::sync::Mutex;

    // 锁对象必须一直被强引用持有，否则被 GC 回收后组播过滤会恢复
    static HOLDER: Mutex<Option<GlobalRef>> = Mutex::new(None);

    let ctx = ndk_context::android_context();
    let vm = match unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) } {
        Ok(vm) => vm,
        Err(e) => {
            eprintln!("[android] 获取 JavaVM 失败：{e}");
            return;
        }
    };
    let mut env = match vm.attach_current_thread() {
        Ok(env) => env,
        Err(e) => {
            eprintln!("[android] 附加 JNI 线程失败：{e}");
            return;
        }
    };

    let result: jni::errors::Result<GlobalRef> = (|| {
        let context = unsafe { JObject::from_raw(ctx.context().cast()) };
        let service = env.new_string("wifi")?;
        let wifi = env
            .call_method(
                &context,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let tag = env.new_string("gws-lan-discovery")?;
        let lock = env
            .call_method(
                &wifi,
                "createMulticastLock",
                "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
                &[JValue::Object(&tag)],
            )?
            .l()?;
        env.call_method(&lock, "setReferenceCounted", "(Z)V", &[JValue::Bool(0)])?;
        env.call_method(&lock, "acquire", "()V", &[])?;
        env.new_global_ref(&lock)
    })();

    match result {
        Ok(lock) => {
            if let Ok(mut holder) = HOLDER.lock() {
                *holder = Some(lock);
            }
            eprintln!("[android] 已持有 Wi-Fi MulticastLock（组播/广播发现）");
        }
        Err(e) => eprintln!("[android] 申请 MulticastLock 失败（可改用手动探测）：{e}"),
    }
}
