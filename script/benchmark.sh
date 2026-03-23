#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT_DIR/target/release/ll-pef"

detect_pcore() {
	local base_freq
	local max_freq=0
	local pcore=0

	for cpu in /sys/devices/system/cpu/cpu[0-9]*; do
		[[ -e "$cpu"/cpufreq/base_frequency ]] || continue
		base_freq=$(cat "$cpu"/cpufreq/base_frequency 2>/dev/null) || continue
		if ((base_freq > max_freq)); then
			max_freq=$base_freq
			pcore=${cpu##*cpu}
		fi
	done

	echo "$pcore"
}

CPU="${CPU:-$(detect_pcore)}"

declare -A ORIGINAL_VALUES

save_system_state() {
	local governor
	for governor in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
		[[ -e "$governor" ]] || continue
		ORIGINAL_VALUES["$governor"]=$(cat "$governor")
	done

	if [[ -e /sys/devices/system/cpu/intel_pstate/no_turbo ]]; then
		ORIGINAL_VALUES["no_turbo"]=$(cat /sys/devices/system/cpu/intel_pstate/no_turbo)
	fi

	if [[ -e /sys/devices/system/cpu/cpufreq/boost ]]; then
		ORIGINAL_VALUES["boost"]=$(cat /sys/devices/system/cpu/cpufreq/boost)
	fi
}

apply_system_tuning() {
	local governor

	for governor in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
		[[ -e "$governor" ]] || continue
		echo performance >"$governor" || true
	done

	if [[ -e /sys/devices/system/cpu/intel_pstate/no_turbo ]]; then
		echo 1 >/sys/devices/system/cpu/intel_pstate/no_turbo || true
	fi

	if [[ -e /sys/devices/system/cpu/cpufreq/boost ]]; then
		echo 0 >/sys/devices/system/cpu/cpufreq/boost || true
	fi
}

restore_system_tuning() {
	local governor
	for governor in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
		[[ -e "$governor" ]] || continue
		[[ -n "${ORIGINAL_VALUES[$governor]:-}" ]] && echo "${ORIGINAL_VALUES[$governor]}" >"$governor" || true
	done

	if [[ -e /sys/devices/system/cpu/intel_pstate/no_turbo ]] && [[ -n "${ORIGINAL_VALUES[no_turbo]:-}" ]]; then
		echo "${ORIGINAL_VALUES[no_turbo]}" >/sys/devices/system/cpu/intel_pstate/no_turbo || true
	fi

	if [[ -e /sys/devices/system/cpu/cpufreq/boost ]] && [[ -n "${ORIGINAL_VALUES[boost]:-}" ]]; then
		echo "${ORIGINAL_VALUES[boost]}" >/sys/devices/system/cpu/cpufreq/boost || true
	fi
}

run_benchmark() {
	local cmd=("$BIN")

	cmd=(taskset -c "$CPU" "${cmd[@]}")

	"${cmd[@]}"
}

main() {
	save_system_state
	apply_system_tuning

	run_benchmark

	restore_system_tuning
}

trap restore_system_tuning EXIT

main "$@"
