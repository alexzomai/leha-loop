# A disposable Ubuntu machine for trying lexa-flow with real agents, away from the user's own Herdr team.
# lexa-flow is built here with `cargo install`, the way a new machine gets it. The agent programs
# (hc, claude, codex) are mounted from the host by run.sh.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends \
      ca-certificates curl git python3 build-essential procps lsof less \
 && rm -rf /var/lib/apt/lists/* \
 && userdel -r ubuntu 2>/dev/null; useradd -m -u 1000 -s /bin/bash agent
USER agent
ENV HOME=/home/agent LANG=C.UTF-8 TERM=xterm-256color
# Rust lives outside the home directory, because run.sh mounts a fresh home over it.
ENV RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo
USER root
RUN mkdir -p /opt/rust /opt/tools && chown agent /opt/rust
USER agent
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --no-modify-path
ENV PATH=/home/agent/.cargo/bin:/opt/rust/cargo/bin:/opt/tools:/opt/codex/bin:/usr/local/bin:/usr/bin:/bin
WORKDIR /home/agent
CMD ["sleep", "infinity"]
