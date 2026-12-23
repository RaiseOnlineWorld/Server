"""Writes tiny.sqlite, the synthetic database of the ro-gamedb tests (no client data).

    python make_tiny.py

Run once; the file is committed. Page size 1024 as in the client's game database.
"""
import os
import sqlite3

PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tiny.sqlite")
if os.path.exists(PATH):
    os.remove(PATH)
db = sqlite3.connect(PATH)
db.execute("PRAGMA page_size = 1024")
db.execute("PRAGMA journal_mode = DELETE")
db.execute('CREATE TABLE "Plain" ("id" INTEGER NOT NULL, "name" TEXT, "rate" REAL, "flag" TINYINT DEFAULT (3))')
db.executemany('INSERT INTO "Plain" VALUES (?, ?, ?, ?)', [
    (1, "Ağaç", 0.5, 1),
    (-7, None, None, 0),
    (1099511627776, "", -2.25, 255),
    (2, "two", 2.0, 2),  # a real without a fraction: SQLite stores it as an integer
])
db.execute("""CREATE TABLE Keyed (
    Num   INTEGER UNIQUE
          NOT NULL
          PRIMARY KEY,
    Value TEXT DEFAULT NonamedEvent NOT NULL)""")
db.executemany("INSERT INTO Keyed VALUES (?, ?)", [(7, "seven"), (5, "five")])
db.execute("CREATE TABLE [Many] (n INTEGER, label TEXT)")
db.executemany("INSERT INTO [Many] VALUES (?, ?)", [(i, "row %03d of the many table" % i) for i in range(400)])
db.execute("CREATE INDEX many_n ON [Many] (n)")
db.execute("CREATE TABLE `Long` (body TEXT)")
db.execute("INSERT INTO `Long` VALUES (?)", ("abcdefghij" * 300,))
db.execute("CREATE TABLE Added (a INTEGER)")
db.executemany("INSERT INTO Added VALUES (?)", [(1,), (2,)])
db.execute("ALTER TABLE Added ADD COLUMN b INTEGER DEFAULT (9)")
db.execute("ALTER TABLE Added ADD COLUMN c TEXT DEFAULT 'x'")
db.execute("ALTER TABLE Added ADD COLUMN d REAL DEFAULT (0)")
db.execute("INSERT INTO Added VALUES (3, 4, 'y', 1.5)")
db.execute("CREATE TABLE Counted (ID INTEGER PRIMARY KEY AUTOINCREMENT, v INTEGER)")
db.executemany("INSERT INTO Counted (v) VALUES (?)", [(10,), (20,)])
db.commit()
db.close()
print(PATH, os.path.getsize(PATH))
