FROM mcr.microsoft.com/devcontainers/base:ubuntu-24.04

RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential cmake git ninja-build \
        python3-numpy python3-scipy python3-matplotlib \
    && rm -rf /var/lib/apt/lists/*
