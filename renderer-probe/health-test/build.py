"""Build the isolated fixture APK using the production callback and shrinker."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

root=Path(__file__).resolve().parents[1]
out=root/'build'/'health-check.apk'
with tempfile.TemporaryDirectory() as tmp:
    copy=Path(tmp)/'renderer-probe'
    for name in ['native','res','surface','tools']:
        shutil.copytree(root/name,copy/name,ignore=shutil.ignore_patterns('__pycache__','*.md','*.sh','carry_reading.py'))
    for name in ['build.py','fetch_health_deps.py','prepare.py','checksums.json']:
        shutil.copy(root/name,copy)
    shutil.copy(root/'health-test/HealthCheck.java',copy/'surface/java/dev/watch8/surface')
    (copy/'surface/AndroidManifest.xml').write_text("""<manifest xmlns:android="http://schemas.android.com/apk/res/android"
        package="dev.watch8.healthcheck" android:versionCode="1">
        <uses-sdk android:minSdkVersion="28" android:targetSdkVersion="35"/>
        <uses-feature android:name="android.hardware.type.watch"/>
        <application android:allowBackup="false" android:label="Wrist health test">
            <activity android:name="dev.watch8.surface.HealthCheck" android:exported="true"/>
        </application>
    </manifest>""")
    import os
    env=dict(os.environ,WATCH8_SURFACE='1',WATCH8_HEALTH='androidx')
    env.setdefault('WATCH8_BUILD_TOOLS',str(root/'build/tools'))
    subprocess.run([sys.executable,copy/'build.py'],env=env,check=True)
    out.parent.mkdir(exist_ok=True)
    shutil.copy(copy/'build/surface/rust-renderer-probe.apk',out)
    print(out)
