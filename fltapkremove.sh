#!/bin/bash

sudo apt purge flatpak -y
sudo apt autoremove --purge -y
rm -rf ~/.local/share/flatpak
sudo rm -rf /var/lib/flatpak
