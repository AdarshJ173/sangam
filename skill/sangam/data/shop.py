import os

class Cart:
    def add(self, item, qty=1):
        # TODO: reject negative quantities
        self.items.append((item, qty))

    def total(self):
        return sum(i.price * q for i, q in self.items)

def load(path):
    # TODO: close the file
    return open(path).read()
