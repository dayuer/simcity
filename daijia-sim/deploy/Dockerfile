# 生产镜像：release.sh 在 Mac 上交叉编译出静态链接的 server（已嵌入 apps/web/dist），
# 在主机上用本地已有的 alpine 打包（国内主机拉不到 Docker Hub，不在主机上编译）。
FROM alpine:3.22
COPY server /usr/local/bin/server
# 一次性旧存档重置（历史线 M1）：新版启动、迁移跑完后 `docker exec sim-server reset_daijia_saves [--yes]`
COPY reset_daijia_saves /usr/local/bin/reset_daijia_saves
USER 10001:10001
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/server"]
