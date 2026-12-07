# Builds the GTK 2 fixture (a C program) against the system's GTK 2.
#
#   make                       # into ./build
#   make BUILD_DIR=/tmp/gtk2   # elsewhere; the RHEL 8 lane mounts the repository
#                              # read-only and builds into $TMPDIR
#
# Needs a C compiler, make, pkg-config and GTK 2's development files
# (gtk2-devel on RHEL/Rocky, libgtk2.0-dev on Debian/Ubuntu).

BUILD_DIR ?= build
CC ?= cc
CFLAGS ?= -O2 -g -Wall -Wextra
PKG_CONFIG ?= pkg-config

TARGET := $(BUILD_DIR)/platynui-test-app-gtk2

.PHONY: all clean
all: $(TARGET)

$(TARGET): main.c | $(BUILD_DIR)
	@$(PKG_CONFIG) --exists gtk+-2.0 || { echo "GTK 2's development files are missing (gtk+-2.0 not found by $(PKG_CONFIG)); install gtk2-devel or libgtk2.0-dev" >&2; exit 1; }
	$(CC) $(CFLAGS) $$($(PKG_CONFIG) --cflags gtk+-2.0) -o $@ main.c $$($(PKG_CONFIG) --libs gtk+-2.0)

$(BUILD_DIR):
	mkdir -p $@

clean:
	rm -rf $(BUILD_DIR)
