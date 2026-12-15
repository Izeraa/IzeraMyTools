#!/bin/bash

# ----------------------------- < REQUISITOS > ----------------------------- #
## Removendo travas eventuais do apt ##
## (;): vai fazer o comando independe do outro : sudo rm /var/lib/dpkg/lock-frontend {;} sudo rm /var/cache/apt/archives/lock;
## {&&} : vai fazer se o outro tiver dado certo : sudo rm /var/lib/dpkg/lock-frontend {&&} sudo rm /var/cache/apt/archives/lock;

# ----------------------------- < /REQUISITOS > ----------------------------- #

# ----------------------------- < REQUISITOS > ----------------------------- #
## Removendo travas eventuais do apt ##
# Removendo travas eventuais do apt, se existirem
[ -f /var/lib/dpkg/lock-frontend ] && sudo rm /var/lib/dpkg/lock-frontend
[ -f /var/cache/apt/archives/lock ] && sudo rm /var/cache/apt/archives/lock
# ----------------------------- < /REQUISITOS > ----------------------------- #

# ----------------------------- < REQUISITOS > ----------------------------- sudo add-apt-repository universe
sudo add-apt-repository universe
sudo apt install libfuse2

# ----------------------------- < /REQUISITOS > ----------------------------- #


