import json
import tempfile
import unittest
from pathlib import Path
from kernel import connect, commit, read, head, project

class Transactions(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.path=Path(self.tmp.name)/'world.db'
        self.db=connect(self.path)
    def tearDown(self):
        self.db.close()
        self.tmp.cleanup()
    def apply(self,ops,base=0):
        return commit(self.db,{'base':base,'author':'test','ops':ops})
    def test_second_writer(self):
        second=connect(self.path)
        try:
            self.apply([dict(op='activate',space='plan',id='hires_more')])
            with self.assertRaisesRegex(ValueError,'conflict'):
                commit(second,dict(base=0,author='other',ops=[dict(op='delete',space='plan',id='hires')]))
            self.assertEqual(project(read(second)[1]['spaces']['plan'])['net']['value'],24000)
        finally:second.close()
    def test_partial_batch(self):
        original=read(self.db)
        with self.assertRaises(ValueError):
            self.apply([dict(op='delete',space='plan',id='sales'),dict(op='space',space='new')])
        self.assertEqual(read(self.db),original)
    def test_nonfinite(self):
        with self.assertRaises(ValueError):
            self.apply([dict(op='patch',space='plan',id='hires',fields={'value':float('nan')})])
        self.assertEqual(head(self.db),0)
    def test_unauthorized_expression(self):
        with self.assertRaisesRegex(ValueError,'unknown operator'):
            self.apply([dict(op='patch',space='plan',id='hires',fields={'value':['file','/tmp']})])
    def test_history_window(self):
        for i in range(33):
            self.apply([dict(op='patch',space='plan',id='hires',fields={'value':i})],i)
        self.assertEqual(self.db.execute('select count(*) from revisions').fetchone()[0],32)
        with self.assertRaisesRegex(ValueError,'unavailable'):
            self.apply([dict(op='restore',revision=0)],33)
        self.assertEqual(head(self.db),33)
if __name__=='__main__':unittest.main()
