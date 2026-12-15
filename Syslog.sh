#!/bin/bash
sudo systemctl stop rsyslog

sudo truncate -s 0 /var/log/syslog

sudo systemctl start rsyslog

df -h /
