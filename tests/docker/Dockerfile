# A disposable machine for trying leha-loop with real agents, away from the user's own Herdr team.
# The agent binaries (hc, claude, codex) and the leha-loop build are mounted from the host by run.sh,
# so the image only needs their runtime: glibc, git, bash, python for the toy project's tests.
FROM archlinux:latest
RUN pacman -Sy --noconfirm --needed git python procps-ng lsof less which && pacman -Scc --noconfirm \
 && useradd -m -u 1000 -s /bin/bash agent
USER agent
ENV HOME=/home/agent LANG=C.UTF-8 TERM=xterm-256color PATH=/opt/tools:/usr/local/bin:/usr/bin:/bin
WORKDIR /home/agent
CMD ["sleep", "infinity"]
