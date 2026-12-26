# NextUI's tg5040 toolchain (gcc 8.3, the Brick's sysroot and SDL2) plus Rust.
# The stock firmware and NextUI run on the same system, so one binary serves both.
FROM ghcr.io/loveretro/tg5040-toolchain:latest

RUN apt-get update && apt-get install -y --no-install-recommends curl && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo
ENV PATH=/opt/cargo/bin:${PATH}
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.95.0 \
        --target aarch64-unknown-linux-gnu --no-modify-path

# SDL2 pulls in GPU libraries that only exist on the device, hence allow-shlib-undefined.
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=/opt/aarch64-nextui-linux-gnu/bin/aarch64-nextui-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-L native=/opt/aarch64-nextui-linux-gnu/aarch64-nextui-linux-gnu/libc/usr/lib -C link-arg=-Wl,--allow-shlib-undefined"
