#!/usr/bin/env bash
# Run the wasm browser test suite against ChromeDriver.
#
# CI installs wasm-bindgen-cli 0.2.130 and a matching ChromeDriver before
# calling this script. The test wasm is stripped when llvm-objcopy is
# available; this keeps the browser process' memory use bounded on shared
# runners. CHROMEDRIVER_REMOTE is understood by wasm-bindgen-test-runner and
# lets us start the driver ourselves so its port can be discovered.
set -euo pipefail

if ! command -v wasm-bindgen-test-runner >/dev/null 2>&1; then
    echo "wasm-bindgen-test-runner is required (wasm-bindgen-cli 0.2.130)" >&2
    exit 1
fi
if ! command -v chromedriver >/dev/null 2>&1; then
    echo "chromedriver is required" >&2
    exit 1
fi

work="${RUNNER_TEMP:-$(mktemp -d)}"
mkdir -p "$work"
artifact_json="$work/cargo-test-artifacts.json"
cargo test --locked --target wasm32-unknown-unknown --no-run --message-format=json >"$artifact_json"

wasm="$(python3 - "$artifact_json" <<'PY'
import json
import sys

found = []
with open(sys.argv[1], encoding="utf-8") as artifacts:
    for line in artifacts:
        try:
            artifact = json.loads(line)
        except json.JSONDecodeError:
            continue
        executable = artifact.get("executable")
        if executable and executable.endswith(".wasm"):
            found.append(executable)
if not found:
    raise SystemExit("no wasm test executable in cargo output")
print(found[-1])
PY
)"

stripped="$work/ziel-wasm-tests.wasm"
if command -v llvm-objcopy >/dev/null 2>&1; then
    llvm-objcopy --strip-debug --remove-section=name "$wasm" "$stripped"
else
    cp "$wasm" "$stripped"
fi

driver_log="$work/chromedriver.log"
chromedriver --port=0 >"$driver_log" 2>&1 &
driver_pid=$!
trap 'kill "$driver_pid" 2>/dev/null || true' EXIT

port=""
for _ in $(seq 1 100); do
    port="$(sed -n 's/.*was started successfully on port \([0-9][0-9]*\).*/\1/p' "$driver_log" | head -n 1)"
    if [ -n "$port" ]; then
        break
    fi
    if ! kill -0 "$driver_pid" 2>/dev/null; then
        echo "chromedriver exited before becoming ready:" >&2
        cat "$driver_log" >&2
        exit 1
    fi
    sleep 0.1
done
if [ -z "$port" ]; then
    echo "chromedriver did not report a port:" >&2
    cat "$driver_log" >&2
    exit 1
fi

export TMPDIR="$work"
export RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-1}"
export CHROMEDRIVER_REMOTE="http://127.0.0.1:${port}"
export WASM_BINDGEN_TEST_WEBDRIVER_JSON="${WASM_BINDGEN_TEST_WEBDRIVER_JSON:-$PWD/webdriver.json}"
export WASM_BINDGEN_TEST_TIMEOUT="${WASM_BINDGEN_TEST_TIMEOUT:-180}"

wasm-bindgen-test-runner "$stripped" "$@"
