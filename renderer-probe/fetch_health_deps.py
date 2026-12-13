"""Pinned AndroidX runtime dependencies; no Android Studio/Gradle installation."""
import concurrent.futures
import hashlib
import json
import pathlib
from prepare import download
import zipfile

GOOGLE = 'https://dl.google.com/dl/android/maven2/'
CENTRAL = 'https://repo.maven.apache.org/maven2/'
DEPS = [
    (GOOGLE, 'androidx.health', 'health-services-client', '1.1.0', 'aar'),
    (GOOGLE, 'androidx.health', 'health-services-client-proto', '1.1.0', 'jar'),
    (GOOGLE, 'androidx.health', 'health-services-client-external-protobuf', '1.1.0', 'jar'),
    (GOOGLE, 'androidx.core', 'core', '1.7.0', 'aar'),
    (GOOGLE, 'androidx.core', 'core-ktx', '1.7.0', 'aar'),
    (GOOGLE, 'androidx.concurrent', 'concurrent-futures', '1.1.0', 'jar'),
    (GOOGLE, 'androidx.concurrent', 'concurrent-futures-ktx', '1.1.0', 'jar'),
    (GOOGLE, 'androidx.annotation', 'annotation-jvm', '1.8.1', 'jar'),
    (CENTRAL, 'org.jetbrains.kotlin', 'kotlin-stdlib', '2.1.20', 'jar'),
    (CENTRAL, 'org.jetbrains.kotlinx', 'kotlinx-coroutines-core-jvm', '1.9.0', 'jar'),
    (CENTRAL, 'com.google.guava', 'guava', '32.0.1-android', 'jar'),
    (CENTRAL, 'com.google.guava', 'failureaccess', '1.0.1', 'jar'),
    (CENTRAL, 'org.jspecify', 'jspecify', '1.0.0', 'jar'),
]

def fetch(directory, dependency):
    base, group, artifact, version, kind = dependency
    name = f'{artifact}-{version}'
    path = directory / f'{name}.{kind}'
    url = f'{base}{group.replace(".", "/")}/{artifact}/{version}/{path.name}'
    download(path, url)
    jar = path
    if kind == 'aar':
        jar = directory / f'{name}.jar'
        with zipfile.ZipFile(path) as archive:
            jar.write_bytes(archive.read('classes.jar'))
    return {'url': url, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'jar': str(jar)}

def dependencies(tools):
    directory = tools / 'health-deps'
    directory.mkdir(exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        records = list(pool.map(lambda item: fetch(directory, item), DEPS))
    (directory / 'resolved.json').write_text(json.dumps(records, indent=2) + '\n')
    return [pathlib.Path(record['jar']) for record in records]
