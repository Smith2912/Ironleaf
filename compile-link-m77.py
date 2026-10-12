#!/usr/bin/env python3
import pathlib,subprocess,sys
root=pathlib.Path(__file__).resolve().parent
raise SystemExit(subprocess.call([sys.executable,str(root/'compile-evidence.py'),'combined']))
