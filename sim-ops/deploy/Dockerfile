# 生产镜像：release.sh 在 Mac 上交叉编译静态链接的 ops-hub 并构建前端 dist，
# 在主机上用本地已有的 alpine:3.22 打包（国内主机拉不到 Docker Hub，不在主机上编译）。
FROM alpine:3.22
COPY ops-hub /usr/local/bin/ops-hub
COPY dist /usr/local/share/ops-web
USER 10001:10001
ENV STATIC_DIR=/usr/local/share/ops-web
EXPOSE 8090
ENTRYPOINT ["/usr/local/bin/ops-hub"]
CMD ["serve"]
