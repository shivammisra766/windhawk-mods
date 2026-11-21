# Regenerates radial-window-switcher.wh.cpp (next to this folder) from the pre-lookup source:
# pre-lookup -> patch-lookup.py -> patch-spotlight.py -> patch-polish.py
# (pre-lookup itself = orig + patch.py + the swipe clamp + patch-parity.py, see radial-switcher-touchpad memory)
import os, shutil, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
root = os.environ.get('RS_ROOT') or os.path.dirname(here)
shutil.copyfile(os.path.join(here, 'radial-window-switcher.pre-lookup.wh.cpp'),
                os.path.join(root, 'radial-window-switcher.wh.cpp'))
env = dict(os.environ, RS_ROOT=root)
for step in ('patch-lookup.py', 'patch-spotlight.py', 'patch-polish.py'):
    subprocess.run([sys.executable, os.path.join(here, step)], check=True, env=env)
