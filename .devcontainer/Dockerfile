FROM mcr.microsoft.com/devcontainers/rust:2-1-trixie

RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential cmake git ninja-build \
        python3-numpy python3-scipy python3-matplotlib \
    && rm -rf /var/lib/apt/lists/*
