#!/usr/bin/env bash
# Run on the CI host with the OneKVM QEMU image and the freshly built x86 IPK.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ONEKVM_DISTRO_DIR=${ONEKVM_DISTRO_DIR:-"$root/../onekvm-distro"}
# shellcheck source=/dev/null
source "$ONEKVM_DISTRO_DIR/scripts/x86/qemu-lib.sh"
BUILD_DIR=${KAS_BUILD_DIR:-"$ONEKVM_DISTRO_DIR/.oe/build-qemux86-64"}
machine=onekvm-qemux86-64
deploy=${DEPLOY_DIR_IMAGE:-"$BUILD_DIR/tmp/deploy/images/$machine"}
prefix="$deploy/onekvm-image-$machine.rootfs"
results_root=${ONEKVM_TEST_RESULTS_DIR:-"$ONEKVM_DISTRO_DIR/.oe/test-results"}
mkdir -p "$results_root"
results=$(mktemp -d "$results_root/oe-x86-rustdesk-XXXXXX")
disk="$results/rustdesk.qcow2"
version=$(cat "$root/.github/rustdesk-upstream-version")
unit=onekvm-extension-rustdesk.service
feed_pid=
stage=setup

cleanup() {
    local status=$?
    set +e
    if (( status != 0 )); then
        echo "result=FAIL stage=$stage" | tee "$results/summary.txt"
        if [[ -n $qemu_pid ]]; then
            guest "journalctl -b --no-pager -n 120 -u $unit -u onekvm-extension-host.service -u onekvm.service" \
                >"$results/guest-failure.log" 2>&1
        fi
    fi
    cleanup_test
    if [[ -n $feed_pid ]]; then
        kill "$feed_pid"
        wait "$feed_pid"
    fi
    rm -f -- "$disk"
    echo "results=$results"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

copy_package() {
    local package
    package=$(find "$1" -mindepth 2 -maxdepth 2 -type f -name "$2" -printf '%T@\t%p\n' |
        sort -nr | sed -n '1s/^[^\t]*\t//p')
    [[ -n $package ]] || { echo "Missing $2 under $1" >&2; exit 1; }
    cp "$package" "$results/rustdesk/$3.ipk"
}

mkdir "$results/rustdesk"
ipks="$BUILD_DIR/tmp/deploy/ipk"
copy_package "${ONEKVM_PREBUILT_IPK_DIR:-$ipks}" 'onekvm-feed-metadata_*_all.ipk' onekvm-feed-metadata
copy_package "$ipks" "onekvm-extension-rustdesk_${version}-*_x86_64*.ipk" onekvm-extension-rustdesk
make_opkg_index "$results/rustdesk"
sign_test_feed "$results/rustdesk"
feed_port=${FEED_PORT:-18082}
python3 -m http.server "$feed_port" --bind 127.0.0.1 --directory "$results/rustdesk" >"$results/feed.log" 2>&1 &
feed_pid=$!
feed_url=http://10.0.2.2:$feed_port
stage=boot
prepare_test_image "$prefix.wic.qcow2" "$disk"
start_qemu "$disk" "$prefix.qemuboot.conf" "$results/qemu.log"
wait_for_healthy_slot
kill -0 "$feed_pid"
install_test_feed_trust

stage=install
guest "set -eu
    grep -qx 'option check_signature 1' /etc/opkg/opkg.conf
    trusted=/usr/share/onekvm/trusted-feed-prefixes
    cat \"\$trusted\" > /run/onekvm/rustdesk-feed-prefixes
    echo '$feed_url' >> /run/onekvm/rustdesk-feed-prefixes
    mount --bind /run/onekvm/rustdesk-feed-prefixes \"\$trusted\"
    printf '%s\\n' 'src/gz onekvm-metadata $feed_url' 'src/gz onekvm-extensions $feed_url' >/etc/opkg/onekvm-feed.conf
    rm -f /data/pkg-state/opkg/lists/* /run/onekvm/opkg-update.json
    onekvm-extension install onekvm-extension-rustdesk
    onekvm-extension validate rustdesk
    onekvm-extension enable rustdesk" 2>&1 | tee "$results/install.log"

stage=web-access
guest "cat /data/onekvm/apps/rustdesk/$version/web/access.json" | cmp - "$root/web/access.json"

stage=configure
password=$(openssl rand -hex 16)
printf '{"settings":{"service_enabled":true,"listen_address":"127.0.0.1","access_control_enabled":true,"password":"%s"}}\n' \
    "$password" | guest 'onekvm-extension configure rustdesk' >/dev/null
guest "set -eu
    for i in \$(seq 1 45); do
        if systemctl is-active --quiet $unit && test -s /data/onekvm/app-data/rustdesk/identity.json; then break; fi
        sleep 1
    done
    systemctl is-active --quiet $unit
    test \"\$(id -u \"\$(systemctl show -p User --value $unit)\")\" -ne 0
    test -s /data/onekvm/app-data/rustdesk/identity.json
    onekvm-extension health rustdesk"

stage=direct-ip
guest -fNT -o ExitOnForwardFailure=yes -L 127.0.0.1:21118:127.0.0.1:21118
# Exercise both the previous protocol baseline and the pinned client. A server
# that echoes the client's version must fail the first login check.
for client_version in 1.4.9 "$version"; do
    stage="direct-ip-$client_version"
    log="$results/probe-$client_version.log"
    printf '%s\n' "$password" | python3 "$root/tools/probe.py" 127.0.0.1 --password-stdin \
        --client-version "$client_version" --expect-version "$version" | tee "$log"
    grep -Fq 'codec=H.264 ' "$log"
done
unset password

stage=remove
guest "set -eu
    onekvm-extension disable rustdesk
    if systemctl is-active --quiet $unit; then exit 1; fi
    onekvm-extension remove onekvm-extension-rustdesk
    onekvm-extension purge rustdesk
    test ! -e /data/onekvm/app-data/rustdesk"
stop_qemu
echo "result=PASS version=$version" | tee "$results/summary.txt"
